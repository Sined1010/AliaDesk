// SPDX-License-Identifier: GPL-3.0-or-later
//! Composes the core pieces into the operations the UI calls. Only files carrying
//! our marker are ever listed, rewritten or removed.
use super::{
    entry::{APPIMAGE_KEY, AppEntry, Kind, MANAGED_KEY, NewEntry, SOURCE_KEY},
    error::{CoreError, Result},
    escape::split_exec_unescaped,
    fsops::{Overwrite, is_managed, reject_symlink, remove_managed, write_atomic},
    generator::{TERMINAL_WRAP, merge, render, render_copy},
    icons::FALLBACK_ICON,
    paths::XdgDirs,
    sanitize::{sanitize_file_name, slug, validate_url},
};
use freedesktop_desktop_entry::DesktopEntry;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    Desktop,
    Menu,
}

impl Location {
    fn mode(self) -> u32 {
        match self {
            Location::Desktop => 0o755,
            Location::Menu => 0o644,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Managed {
    pub path: PathBuf,
    pub location: Location,
    pub name: String,
    pub icon: Option<String>,
    pub source: Option<String>,
    pub appimage: bool,
    pub exec_target: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopStatus {
    Ready(PathBuf),
    Missing(Option<PathBuf>),
    ReadOnly(PathBuf),
}

pub fn desktop_status(dirs: &XdgDirs) -> DesktopStatus {
    let Some(d) = &dirs.desktop else {
        return DesktopStatus::Missing(None);
    };
    let canon = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if canon(d) == canon(&dirs.home) {
        return DesktopStatus::Missing(None);
    }
    if !fs::metadata(d).is_ok_and(|m| m.is_dir()) {
        return DesktopStatus::Missing(Some(d.clone()));
    }
    let probe = d.join(format!(".aliadesk-probe-{}", std::process::id()));
    match write_atomic(&probe, b"", 0o600, Overwrite::Never) {
        // Exists: a probe left by a crashed run; the temp file before it was written, so the
        // folder is writable. Both are our own hidden 0-byte files.
        Ok(()) | Err(CoreError::Exists(_)) => {
            let _ = fs::remove_file(&probe);
            DesktopStatus::Ready(d.clone())
        }
        Err(_) => DesktopStatus::ReadOnly(d.clone()),
    }
}

fn parse(path: &Path) -> Result<DesktopEntry> {
    let text = fs::read_to_string(path)?;
    let de = DesktopEntry::from_str(path, &text, None::<&[&str]>)
        .map_err(|e| CoreError::Invalid(e.to_string()))?;
    Ok(de)
}

/// Value of an unlocalized key; the parser already resolved the escapes.
fn val(de: &DesktopEntry, key: &str) -> Option<String> {
    de.desktop_entry(key).map(str::to_owned)
}

/// Exec argv without a leading terminal wrapper, plus whether it was there.
fn argv(de: &DesktopEntry) -> Result<(Vec<String>, bool)> {
    let raw = de
        .desktop_entry("Exec")
        .ok_or_else(|| CoreError::Invalid("no Exec".into()))?;
    let mut v = split_exec_unescaped(raw)?;
    let w = TERMINAL_WRAP;
    if v.len() > w.len() && v.iter().zip(w).all(|(a, b)| a == b) {
        v.drain(..w.len());
        return Ok((v, true));
    }
    Ok((v, false))
}

fn exec_target(argv: &[String]) -> Option<PathBuf> {
    match argv {
        [p] if p.starts_with('/') => Some(p.into()),
        [x, t] if x == "xdg-open" => Some(t.into()),
        _ => None,
    }
}

/// `NotManaged` without our marker: one parse serves both the check and the fields.
fn managed_from(path: PathBuf, location: Location) -> Result<Managed> {
    let de = parse(&path)?;
    if de.desktop_entry(MANAGED_KEY) != Some("true") {
        return Err(CoreError::NotManaged(path));
    }
    Ok(Managed {
        location,
        name: val(&de, "Name").unwrap_or_default(),
        icon: val(&de, "Icon"),
        source: val(&de, SOURCE_KEY),
        appimage: de.desktop_entry(APPIMAGE_KEY) == Some("true"),
        // unparsable Exec: target unknown, the listing still works
        exec_target: argv(&de).ok().and_then(|(a, _)| exec_target(&a)),
        path,
    })
}

pub fn list_managed(dirs: &XdgDirs) -> Vec<Managed> {
    let places = [
        (dirs.desktop.clone(), Location::Desktop),
        (Some(dirs.menu_dir()), Location::Menu),
    ];
    let mut out = Vec::new();
    for (dir, loc) in places {
        let Some(Ok(rd)) = dir.map(fs::read_dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let is_file = fs::symlink_metadata(&p).is_ok_and(|m| m.is_file());
            if is_file
                && p.extension().is_some_and(|x| x == "desktop")
                && let Ok(m) = managed_from(p, loc)
            {
                out.push(m);
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The program, file or folder of an own entry does not exist. A folder that cannot be read
/// and a target that is no path (web link, program with arguments) never count.
pub fn target_missing(m: &Managed) -> bool {
    m.source.is_none()
        && m.exec_target.as_deref().is_some_and(|t| {
            t.is_absolute()
                && fs::metadata(t).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        })
}

/// A path or name without the characters a launcher quotes or doubles.
fn bare(s: &str) -> String {
    s.replace(['\\', '"', '%'], "")
}

/// Launcher text without its quoting and escapes, for comparing it with a `bare` path.
fn plain(s: &str) -> String {
    let spaces = |part: &str| {
        let escapes = ["\\s", "\\t", "\\n", "\\r"];
        escapes
            .iter()
            .fold(part.to_owned(), |p, e| p.replace(e, " "))
    };
    // an escaped backslash first: the letter after it is no escape
    bare(&s.split("\\\\").map(spaces).collect::<String>())
}

fn part_of_name(c: char) -> bool {
    c.is_alphanumeric() || "-_.".contains(c)
}

/// A launcher that now starts `new` still names `old` outside of comments. The file name is
/// enough, since a folder can be spelled in many ways; if both files have the same name, the
/// full path counts. Unreadable counts as yes: the answer decides about deleting `old`.
pub fn still_names(launcher: &Path, old: &Path, new: &Path) -> bool {
    let by_name = old.file_name().filter(|n| Some(*n) != new.file_name());
    let needle = bare(&by_name.unwrap_or(old.as_os_str()).to_string_lossy());
    let new = bare(&new.to_string_lossy());
    let names = |line: &str| {
        let line = plain(line);
        let key = line.split('=').next().unwrap_or_default().trim();
        // a program can be named without its folder
        let program = key == "Exec" || key == "TryExec";
        !key.starts_with('#')
            && line.match_indices(&needle).any(|(i, _)| {
                let (before, end) = (&line[..i], i + needle.len());
                let begins = match by_name {
                    Some(_) => before.ends_with('/') || program && !before.ends_with(part_of_name),
                    None => !before.ends_with(part_of_name),
                };
                let ends = !line[end..].starts_with(|c| c == '/' || part_of_name(c));
                // the old name can be a part of the new path
                let in_new = || {
                    line.match_indices(&new)
                        .any(|(n, _)| n <= i && end <= n + new.len())
                };
                begins && ends && !in_new()
            })
    };
    fs::read(launcher).map_or(true, |b| String::from_utf8_lossy(&b).lines().any(names))
}

/// The first launcher (app folders, autostart and desktop, foreign ones included) that names
/// this file, `skip` aside. Compares the raw text without quoting, so one hit too many is
/// possible, but `LM-App` is not `App`.
pub fn mentions(dirs: &XdgDirs, file_name: &str, skip: &[PathBuf]) -> Option<PathBuf> {
    let name = bare(file_name);
    let names = |text: &str| {
        text.match_indices(&name)
            .any(|(i, _)| !text[..i].ends_with(part_of_name))
    };
    let mut files = Vec::new();
    let autostart = dirs.config_home.join("autostart");
    for dir in dirs.app_dirs().iter().chain([&autostart]) {
        super::scanner::collect(dir, &mut files);
    }
    // top level only: the desktop can be the home folder
    if let Some(rd) = dirs.desktop.as_ref().and_then(|d| fs::read_dir(d).ok()) {
        files.extend(
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "desktop") && p.is_file()),
        );
    }
    files.sort();
    files.into_iter().find(|p| {
        !skip.contains(p) && fs::read(p).is_ok_and(|b| names(&plain(&String::from_utf8_lossy(&b))))
    })
}

/// Never replaces an existing file: a foreign file of the same name gives `Exists`.
pub fn link_app(dirs: &XdgDirs, app: &AppEntry) -> Result<PathBuf> {
    let DesktopStatus::Ready(d) = desktop_status(dirs) else {
        return Err(CoreError::DesktopUnavailable);
    };
    let id = sanitize_file_name(&app.id)?;
    let text = render_copy(&fs::read_to_string(&app.path)?, &id)?;
    let target = d.join(&id);
    write_atomic(
        &target,
        text.as_bytes(),
        Location::Desktop.mode(),
        Overwrite::Never,
    )?;
    Ok(target)
}

/// The desktop copy starts the app in another way than its launcher does now, usually since
/// an update. Names, translations and icons do not count.
pub fn outdated(app: &AppEntry, copy: &Managed) -> bool {
    let start = |d: &DesktopEntry| {
        let keys = [d.exec(), d.try_exec(), d.path()];
        (keys.map(|k| k.map(str::to_owned)), d.terminal())
    };
    match (parse(&app.path), parse(&copy.path)) {
        (Ok(now), Ok(then)) => start(&now) != start(&then),
        _ => false,
    }
}

/// Writes the desktop copy of an app anew, in one step.
pub fn refresh_copy(app: &AppEntry, copy: &Managed) -> Result<()> {
    let text = render_copy(&fs::read_to_string(&app.path)?, &app.id)?;
    overwrite(copy, &text)
}

pub fn unlink_app(dirs: &XdgDirs, app_id: &str) -> Result<()> {
    for m in list_managed(dirs) {
        if m.location == Location::Desktop && m.source.as_deref() == Some(app_id) {
            remove_managed(&m.path)?;
        }
    }
    Ok(())
}

fn taken(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

pub fn create(dirs: &XdgDirs, e: &NewEntry, desktop: bool, menu: bool) -> Result<Vec<PathBuf>> {
    let text = render(e)?;
    let desktop_dir = if desktop {
        match desktop_status(dirs) {
            DesktopStatus::Ready(d) => Some(d),
            _ => return Err(CoreError::DesktopUnavailable),
        }
    } else {
        None
    };
    let menu_dir = menu.then(|| dirs.menu_dir());
    let s = slug(&e.name);
    for n in 1..=99 {
        let file = if n == 1 {
            format!("aliadesk-{s}.desktop")
        } else {
            format!("aliadesk-{s}-{n}.desktop")
        };
        let dp = desktop_dir.as_ref().map(|d| d.join(&file));
        let mp = menu_dir.as_ref().map(|d| d.join(&file));
        // checked in both folders even when only one is written: the list pairs own menu
        // and desktop entries by file name, so a shared name would join unrelated entries
        let both = [dirs.desktop.clone(), Some(dirs.menu_dir())];
        if both.iter().flatten().any(|d| taken(&d.join(&file))) {
            continue;
        }
        let mut done = Vec::new();
        if let Some(p) = &dp {
            match write_atomic(
                p,
                text.as_bytes(),
                Location::Desktop.mode(),
                Overwrite::Never,
            ) {
                Ok(()) => done.push(p.clone()),
                Err(CoreError::Exists(_)) => continue,
                Err(err) => return Err(err),
            }
        }
        if let (Some(p), Some(dir)) = (&mp, &menu_dir) {
            let r = fs::create_dir_all(dir)
                .map_err(CoreError::from)
                .and_then(|()| {
                    write_atomic(p, text.as_bytes(), Location::Menu.mode(), Overwrite::Never)
                });
            match r {
                Ok(()) => done.push(p.clone()),
                Err(err) => {
                    for d in &done {
                        let _ = fs::remove_file(d); // written by us a moment ago
                    }
                    if matches!(err, CoreError::Exists(_)) {
                        continue;
                    }
                    return Err(err);
                }
            }
        }
        return Ok(done);
    }
    Err(CoreError::Invalid("too many entries with this name".into()))
}

/// Desktop copy of an own menu entry under the menu file's name, so the list pairs the two
/// by name. A foreign file of that name gives `Exists`; a `-N` name would pair by guesswork.
pub fn copy_to_desktop(dirs: &XdgDirs, menu: &Managed) -> Result<PathBuf> {
    let DesktopStatus::Ready(d) = desktop_status(dirs) else {
        return Err(CoreError::DesktopUnavailable);
    };
    let name = menu
        .path
        .file_name()
        .ok_or_else(|| CoreError::Invalid("file name".into()))?;
    let target = d.join(name);
    let text = merge(
        &render(&load(menu)?)?,
        &fs::read_to_string(&menu.path)?,
        None,
    )?;
    write_atomic(
        &target,
        text.as_bytes(),
        Location::Desktop.mode(),
        Overwrite::Never,
    )?;
    Ok(target)
}

/// Saves the fields of the form. Lines added by hand stay, and those that name the started
/// file follow it.
pub fn update(m: &Managed, e: &NewEntry) -> Result<()> {
    let text = render(e)?;
    check_ours(m)?;
    let to = match &e.kind {
        Kind::AppImage(p) | Kind::Executable(p) | Kind::Open(p) => Some(p.as_path()),
        Kind::Url(_) => None,
    };
    let from = m.exec_target.as_deref().filter(|p| p.is_absolute());
    let moved = from.zip(to).filter(|(from, to)| from != to);
    overwrite(m, &merge(&text, &fs::read_to_string(&m.path)?, moved)?)
}

fn check_ours(m: &Managed) -> Result<()> {
    reject_symlink(&m.path)?;
    if !is_managed(&m.path) {
        return Err(CoreError::NotManaged(m.path.clone()));
    }
    Ok(())
}

/// Only a file that is still ours is replaced.
fn overwrite(m: &Managed, text: &str) -> Result<()> {
    check_ours(m)?;
    write_atomic(
        &m.path,
        text.as_bytes(),
        m.location.mode(),
        Overwrite::Confirmed,
    )
}

/// Also drops an icon saved from an AppImage once no other entry uses it.
pub fn remove(dirs: &XdgDirs, m: &Managed) -> Result<()> {
    remove_managed(&m.path)?;
    if let Some(icon) = &m.icon {
        super::appimage_icon::forget(dirs, icon);
    }
    Ok(())
}

pub fn load(m: &Managed) -> Result<NewEntry> {
    if !is_managed(&m.path) {
        return Err(CoreError::NotManaged(m.path.clone()));
    }
    let de = parse(&m.path)?;
    let (argv, wrapped) = argv(&de)?;
    let bad = || CoreError::Invalid("unexpected Exec".into());
    let kind = if de.desktop_entry(APPIMAGE_KEY) == Some("true") {
        Kind::AppImage(exec_target(&argv).ok_or_else(bad)?)
    } else {
        match argv.as_slice() {
            [x, t] if x == "xdg-open" => match validate_url(t) {
                Ok(u) => Kind::Url(u),
                Err(_) => Kind::Open(t.into()),
            },
            [p] => Kind::Executable(p.into()),
            _ => return Err(bad()),
        }
    };
    Ok(NewEntry {
        kind,
        name: val(&de, "Name").unwrap_or_default(),
        comment: val(&de, "Comment"),
        icon: val(&de, "Icon").filter(|i| i != FALLBACK_ICON),
        categories: val(&de, "Categories")
            .unwrap_or_default()
            .split(';')
            .filter(|c| !c.is_empty())
            .map(str::to_owned)
            .collect(),
        terminal: wrapped || de.desktop_entry("Terminal") == Some("true"),
        workdir: val(&de, "Path").map(PathBuf::from),
    })
}
