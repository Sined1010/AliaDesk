// SPDX-License-Identifier: GPL-3.0-or-later
//! AppImage lifecycle. Files are inspected for their header and optional icon, never executed.
use super::{
    appimage_icon,
    entry::{Kind, NewEntry},
    error::{CoreError, Result},
    fsops::{
        Overwrite, add_exec, copy_into, ensure_dir, make_executable, move_into, open_as,
        open_checked, reject_symlink,
    },
    generator,
    integration::{self, DesktopStatus, Location, Managed},
    paths::XdgDirs,
    sanitize::{appimage_file_name, ensure_inside},
};
use std::{
    fs,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// ELF magic plus the AppImage type marker `AI\x01` / `AI\x02` at offset 8.
pub fn is_appimage(path: &Path) -> Result<bool> {
    Ok(has_magic(&open_checked(path)?.0))
}

fn has_magic(mut f: &fs::File) -> bool {
    let mut h = [0u8; 16];
    // shorter than 16 bytes: not an AppImage
    f.read_exact(&mut h).is_ok()
        && h[..4] == *b"\x7fELF"
        && matches!(&h[8..11], b"AI\x01" | b"AI\x02")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    InPlace,
    Move,
    Copy,
}

#[derive(Debug, Clone)]
pub struct ImportOptions {
    pub placement: Placement,
    pub make_executable: bool,
    pub desktop: bool,
    pub menu: bool,
    pub name: String,
    pub icon: Option<String>,
    pub categories: Vec<String>,
    /// Applies to the AppImage file only; entries never overwrite.
    pub overwrite_appimage: Overwrite,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub appimage: PathBuf,
    pub entries: Vec<PathBuf>,
}

pub fn import(
    dirs: &XdgDirs,
    appimage_dir: &Path,
    src: &Path,
    o: &ImportOptions,
) -> Result<Imported> {
    // Hold the checked file: InPlace works on this descriptor, never on the name again.
    let (src_file, src_meta) = open_checked(src)?;
    if !has_magic(&src_file) {
        return Err(CoreError::NotAppImage);
    }
    if !o.desktop && !o.menu {
        return Err(CoreError::Invalid("no entry requested".into()));
    }
    if o.desktop && !matches!(integration::desktop_status(dirs), DesktopStatus::Ready(_)) {
        return Err(CoreError::DesktopUnavailable);
    }
    // Everything that can fail cheaply is checked before the file is touched.
    let entry = |t: &Path| NewEntry {
        kind: Kind::AppImage(t.to_path_buf()),
        name: o.name.clone(),
        comment: None,
        icon: o.icon.clone(),
        categories: o.categories.clone(),
        terminal: false,
        workdir: None,
    };
    let file_name = match o.placement {
        Placement::InPlace => None,
        _ => Some(import_name(src)?),
    };
    let provisional = match &file_name {
        Some(n) => appimage_dir.join(n),
        None => {
            let canon = fs::canonicalize(src)?;
            open_as(&canon, &src_meta)?; // the launcher must point at the checked file
            canon
        }
    };
    generator::render(&entry(&provisional))?;
    let target = match file_name {
        None => provisional,
        Some(n) => folder_target(dirs, appimage_dir, &n, o.overwrite_appimage)?,
    };
    let mut entry = entry(&target);
    // read and rendered before the file is touched, as in `replace`
    let followers = match o.placement {
        Placement::Move => launchers_to(dirs, &target, None, Some(src), &[])?,
        Placement::InPlace | Placement::Copy => Vec::new(),
    };
    // tries every launcher, reports the first failure
    let follow = || {
        let results = followers.iter().map(|(m, e)| integration::update(m, e));
        results.fold(Ok(()), Result::and)
    };
    // older launchers may point at a file a confirmed import replaces
    let replaced = o.placement != Placement::InPlace && fs::symlink_metadata(&target).is_ok();
    match o.placement {
        Placement::InPlace => {}
        Placement::Move => move_into(src, &target, o.overwrite_appimage)?,
        Placement::Copy => copy_into(src, &target, o.overwrite_appimage)?,
    }
    let created = (|| {
        if o.make_executable {
            match o.placement {
                Placement::InPlace => add_exec(&src_file, &src_meta)?,
                _ => make_executable(&target)?,
            }
        }
        if entry.icon.is_none() {
            entry.icon = appimage_icon::save(&src_file, dirs);
        }
        integration::create(dirs, &entry, o.desktop, o.menu)
    })();
    match created {
        Ok(entries) => match follow() {
            Ok(()) => Ok(Imported {
                appimage: target,
                entries,
            }),
            // the new entries already use the file: it stays
            Err(e) => Err(CoreError::Kept {
                path: target,
                reason: Box::new(e),
            }),
        },
        Err(e) => {
            // a replaced file is gone already: undoing would also take the new one away
            if !replaced {
                rollback(o.placement, src, &target);
            }
            if o.placement != Placement::InPlace && fs::symlink_metadata(&target).is_ok() {
                // replaced, or could not move it back: say where the AppImage is
                let _ = follow(); // the first error is what the caller sees
                return Err(CoreError::Kept {
                    path: target,
                    reason: Box::new(e),
                });
            }
            Err(e)
        }
    }
}

fn import_name(src: &Path) -> Result<String> {
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| CoreError::Invalid("file name".into()))?;
    appimage_file_name(name)
}

/// The entry, started with `target` instead; an error if it cannot be written that way.
fn retarget(mut e: NewEntry, target: &Path) -> Result<NewEntry> {
    let target = target.to_path_buf();
    e.kind = match e.kind {
        Kind::Executable(_) => Kind::Executable(target),
        Kind::Open(_) => Kind::Open(target),
        Kind::AppImage(_) | Kind::Url(_) => Kind::AppImage(target),
    };
    generator::render(&e).map(|_| e)
}

/// Our launchers of the `old` and the `moved` file, `skip` aside, with their entries for
/// `target`. Copies of installed apps (`source`) stay as they are: `update` would drop the
/// note about their source.
///
/// A start line changed by hand cannot be written anew. If it names the `moved` file, that is
/// an error: the launcher would be left without its file. The `old` file stays in that case.
fn launchers_to(
    dirs: &XdgDirs,
    target: &Path,
    old: Option<&Path>,
    moved: Option<&Path>,
    skip: &[Managed],
) -> Result<Vec<(Managed, NewEntry)>> {
    let starts = |m: &Managed| {
        let t = m.exec_target.as_deref();
        t.is_some_and(|t| old.iter().chain(&moved).any(|f| same_path(t, f)))
    };
    // the folder can be linked, and the launcher can name either path
    let real = moved.and_then(|f| fs::canonicalize(f).ok());
    let left_behind = |m: &Managed| {
        let names = |f: &Path| integration::still_names(&m.path, f, target);
        m.exec_target.is_none()
            && integration::load(m).is_err()
            && moved.into_iter().chain(real.as_deref()).any(names)
    };
    integration::list_managed(dirs)
        .into_iter()
        .filter(|m| m.source.is_none() && !skip.iter().any(|s| s.path == m.path))
        .filter(|m| starts(m) || left_behind(m))
        .map(|m| {
            let e = integration::load(&m).and_then(|e| retarget(e, target));
            Ok((m.clone(), e.map_err(|e| blocked_by(&m, e))?))
        })
        .collect()
}

fn blocked_by(m: &Managed, reason: CoreError) -> CoreError {
    CoreError::Launcher {
        path: m.path.clone(),
        reason: Box::new(reason),
    }
}

/// Creates the AppImage folder if needed; a taken name gives `Exists` unless confirmed.
fn folder_target(
    dirs: &XdgDirs,
    appimage_dir: &Path,
    name: &str,
    ow: Overwrite,
) -> Result<PathBuf> {
    let t = ensure_dir(appimage_dir, &dirs.home)?.join(name);
    if ow == Overwrite::Never && fs::symlink_metadata(&t).is_ok() {
        return Err(CoreError::Exists(t));
    }
    Ok(t)
}

/// Where `import` puts the file for Move/Copy, in the canonical folder like `ensure_dir`;
/// `None` for InPlace (never overwrites), a missing folder or a bad name.
/// Lets the UI check that an overwrite confirmation still matches the target.
pub fn planned_target(appimage_dir: &Path, src: &Path, p: Placement) -> Option<PathBuf> {
    if p == Placement::InPlace {
        return None;
    }
    let name = appimage_file_name(src.file_name()?.to_str()?).ok()?;
    Some(fs::canonicalize(appimage_dir).ok()?.join(name))
}

/// Best effort; the original error is what the caller sees.
fn rollback(p: Placement, src: &Path, target: &Path) {
    match p {
        Placement::InPlace => {}
        // Never delete after a move: target may be the only copy. If the source name is
        // taken meanwhile, the file stays at target.
        Placement::Move => {
            let _ = move_into(target, src, Overwrite::Never);
        }
        // src still holds the data: delete the copy unless it is the very same file
        Placement::Copy => {
            let same = matches!((fs::metadata(src), fs::metadata(target)),
                (Ok(a), Ok(b)) if a.dev() == b.dev() && a.ino() == b.ino());
            if !same {
                let _ = fs::remove_file(target);
            }
        }
    }
}

pub(super) fn same_path(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Top level only; symlinks and non-AppImages are skipped.
pub fn scan_unintegrated(appimage_dir: &Path, managed: &[Managed]) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(appimage_dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("appimage"))
                && is_appimage(p).unwrap_or(false)
                && !managed
                    .iter()
                    .any(|m| m.exec_target.as_deref().is_some_and(|t| same_path(t, p)))
        })
        .collect();
    out.sort();
    out
}

/// What happens to the old file once every launcher uses the new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OldFile {
    Keep,
    Delete,
}

#[derive(Debug, Clone)]
pub struct ReplaceOptions {
    pub placement: Placement,
    pub make_executable: bool,
    /// Applies to the AppImage file only.
    pub overwrite_appimage: Overwrite,
    pub old_file: OldFile,
}

/// Why the old file stayed although it should be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// Outside the AppImage folder, a symlink, no AppImage (see `deletable`), or read-only.
    ByRule,
    /// This launcher still names it.
    UsedBy(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replaced {
    pub appimage: PathBuf,
    pub deleted_file: Option<PathBuf>,
    pub kept: Option<Kept>,
}

/// Where the new version goes; `fixed`: it already lies in the right place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placing {
    pub fixed: bool,
    pub default: Placement,
}

/// A file beside the old one or in the AppImage folder stays there. Otherwise it is
/// moved into the folder if the old one lives there.
pub fn placing(appimage_dir: &Path, old: &Path, new: &Path) -> Placing {
    let inside = |p: &Path, dir: &Path| p.parent().is_some_and(|d| same_path(d, dir));
    let fixed = inside(new, appimage_dir) || old.parent().is_some_and(|d| inside(new, d));
    Placing {
        fixed,
        default: if !fixed && inside(old, appimage_dir) {
            Placement::Move
        } else {
            Placement::InPlace
        },
    }
}

/// A symlink to `file` in the AppImage folder or in the user's command folders.
fn link_to(dirs: &XdgDirs, appimage_dir: &Path, file: &Path) -> Option<PathBuf> {
    let bin = [".local/bin", "bin"].map(|d| dirs.home.join(d));
    std::iter::once(appimage_dir)
        .chain(bin.iter().map(PathBuf::as_path))
        .filter_map(|d| fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten().map(|e| e.path()))
        .find(|p| p != file && p.is_symlink() && same_path(p, file))
}

/// The first launcher or link that still uses `file`, `skip` aside.
fn used_by(dirs: &XdgDirs, appimage_dir: &Path, file: &Path, skip: &[PathBuf]) -> Option<PathBuf> {
    // our own launchers tell exactly which file they start
    let others = integration::list_managed(dirs).into_iter().filter(|m| {
        let target = m.exec_target.as_deref();
        target.is_some_and(|t| t.is_absolute() && !same_path(t, file))
    });
    let skip: Vec<PathBuf> = others.map(|m| m.path).chain(skip.to_vec()).collect();
    file.file_name()
        .and_then(|n| integration::mentions(dirs, &n.to_string_lossy(), &skip))
        .or_else(|| link_to(dirs, appimage_dir, file))
}

/// What the UI must know before it asks about a replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplaceProbe {
    pub placing: Placing,
    pub old_deletable: bool,
    /// The old file is there, but the rules of `deletable` keep it.
    pub old_stays: bool,
    /// Moved or copied, the new file would overwrite the old one.
    pub over_old: bool,
}

pub fn probe_replace(dirs: &XdgDirs, appimage_dir: &Path, old: &Path, new: &Path) -> ReplaceProbe {
    let old_deletable = deletable(dirs, appimage_dir, old).is_some();
    ReplaceProbe {
        placing: placing(appimage_dir, old, new),
        old_deletable,
        old_stays: !old_deletable && fs::symlink_metadata(old).is_ok(),
        over_old: planned_target(appimage_dir, new, Placement::Move)
            .is_some_and(|t| same_path(&t, old)),
    }
}

/// Puts `new` in the place of `old` and points our launchers at it. `row` are the edited
/// entries: they get `entry` with the new target, all others only the new target.
///
/// The old file goes last, and only if every launcher was switched. After a failure both
/// files are there and the call can be repeated with the reported path.
pub fn replace(
    dirs: &XdgDirs,
    appimage_dir: &Path,
    old: &Path,
    new: &Path,
    row: &[Managed],
    entry: &NewEntry,
    o: &ReplaceOptions,
) -> Result<Replaced> {
    let (new_file, new_meta) = open_checked(new)?;
    if !has_magic(&new_file) {
        return Err(CoreError::NotAppImage);
    }
    if fs::metadata(old).is_ok_and(|m| m.dev() == new_meta.dev() && m.ino() == new_meta.ino()) {
        return Err(CoreError::SameFile);
    }
    let target = match o.placement {
        Placement::InPlace => {
            let canon = fs::canonicalize(new)?;
            open_as(&canon, &new_meta)?; // the launchers must point at the checked file
            canon
        }
        _ => folder_target(dirs, appimage_dir, &import_name(new)?, o.overwrite_appimage)?,
    };

    // Everything is read and rendered before a file is touched.
    let moved = (o.placement == Placement::Move).then_some(new);
    let mut todo = launchers_to(dirs, &target, Some(old), moved, row)?;
    // the edited row last: until it is switched, the form can repeat the whole step
    for m in row {
        integration::load(m).map_err(|e| blocked_by(m, e))?; // still there and ours
        todo.push((m.clone(), retarget(entry.clone(), &target)?));
    }

    match o.placement {
        Placement::InPlace => {}
        Placement::Move => move_into(new, &target, o.overwrite_appimage)?,
        Placement::Copy => copy_into(new, &target, o.overwrite_appimage)?,
    }
    let switched = (|| {
        if o.make_executable {
            make_executable(&target)?;
        }
        // an icon taken from the old version follows the new one, a chosen icon stays
        let auto = |e: &NewEntry| {
            let icon = e.icon.as_deref();
            icon.is_none_or(|i| appimage_icon::is_saved(dirs, i))
        };
        let icon = todo
            .iter()
            .any(|(_, e)| auto(e))
            .then(|| appimage_icon::save(&new_file, dirs))
            .flatten();
        for (m, e) in &mut todo {
            if icon.is_some() && auto(e) {
                e.icon.clone_from(&icon);
            }
            integration::update(m, e)?;
        }
        for old in todo.iter().filter_map(|(m, _)| m.icon.as_deref()) {
            appimage_icon::forget(dirs, old);
        }
        Ok(())
    })();
    if let Err(e) = switched {
        let e: CoreError = e;
        return Err(CoreError::Unfinished {
            kept: target,
            reason: Box::new(e),
        });
    }

    let mut r = Replaced {
        appimage: target,
        deleted_file: None,
        kept: None,
    };
    // Compared only now: after the move the old path can lead to the new file, through a
    // linked folder or on a drive that ignores upper and lower case.
    let is_target = match (fs::metadata(old), fs::metadata(&r.appimage)) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        (_, Err(_)) => true, // the new file cannot be seen: delete nothing
        (Err(_), _) => false,
    };
    if o.old_file == OldFile::Keep || is_target || fs::symlink_metadata(old).is_err() {
        return Ok(r);
    }
    let done: Vec<PathBuf> = todo.into_iter().map(|(m, _)| m.path).collect();
    // a line added by hand that `update` could not lead to the new file
    let names_old = |p: &&PathBuf| integration::still_names(p, old, &r.appimage);
    if let Some(p) = done.iter().find(names_old) {
        r.kept = Some(Kept::UsedBy(p.clone()));
        return Ok(r);
    }
    match (
        used_by(dirs, appimage_dir, old, &done),
        deletable(dirs, appimage_dir, old),
    ) {
        (Some(by), _) => r.kept = Some(Kept::UsedBy(by)),
        // everything is switched: a file that cannot be deleted is no failure
        (None, Some(p)) if fs::remove_file(&p).is_ok() => r.deleted_file = Some(p),
        (None, _) => r.kept = Some(Kept::ByRule),
    }
    Ok(r)
}

/// Saves an edited row. An AppImage without a chosen icon gets its embedded one, as at the
/// import. A saved icon goes once no entry uses it.
pub fn update(dirs: &XdgDirs, row: &[Managed], mut e: NewEntry) -> Result<()> {
    if let (None, Kind::AppImage(p)) = (&e.icon, &e.kind) {
        // a missing file must not block the edit
        e.icon = open_checked(p)
            .ok()
            .and_then(|(f, _)| appimage_icon::save(&f, dirs));
    }
    for m in row {
        integration::update(m, &e)?;
    }
    for old in row.iter().filter_map(|m| m.icon.as_deref()) {
        appimage_icon::forget(dirs, old);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoveScope {
    MenuOnly,
    Everything,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removed {
    pub entries: Vec<PathBuf>,
    pub deleted_file: Option<PathBuf>,
    pub kept_file: Option<PathBuf>,
    /// The file stayed because this launcher or link still uses it.
    pub used_by: Option<PathBuf>,
}

/// The path to delete, or `None`: a symlink, a file outside appimage_dir or no longer an
/// AppImage, or a folder that is foreign or world-writable (the import checks, repeated)
/// is kept, not an error.
pub fn deletable(dirs: &XdgDirs, appimage_dir: &Path, target: &Path) -> Option<PathBuf> {
    let dir_ok = matches!((fs::metadata(appimage_dir), fs::metadata(&dirs.home)),
        (Ok(d), Ok(h)) if d.uid() == h.uid() && d.mode() & 0o002 == 0);
    reject_symlink(target).ok()?;
    ensure_inside(appimage_dir, target)
        .ok()
        .filter(|p| dir_ok && is_appimage(p).unwrap_or(false))
}

pub fn remove(
    dirs: &XdgDirs,
    appimage_dir: &Path,
    target: &Path,
    scope: RemoveScope,
) -> Result<Removed> {
    let found: Vec<Managed> = integration::list_managed(dirs)
        .into_iter()
        .filter(|m| {
            m.appimage
                && m.exec_target
                    .as_deref()
                    .is_some_and(|t| same_path(t, target))
        })
        .collect();
    if found.is_empty() {
        return Err(CoreError::NotManaged(target.to_path_buf()));
    }
    let mut r = Removed {
        entries: Vec::new(),
        deleted_file: None,
        kept_file: None,
        used_by: None,
    };
    for m in found
        .iter()
        .filter(|m| scope == RemoveScope::Everything || m.location == Location::Menu)
    {
        integration::remove(dirs, m)?;
        r.entries.push(m.path.clone());
    }
    if scope == RemoveScope::Everything {
        let deletable = deletable(dirs, appimage_dir, target);
        if deletable.is_some() {
            r.used_by = used_by(dirs, appimage_dir, target, &r.entries);
        }
        if let Some(p) = deletable.filter(|_| r.used_by.is_none()) {
            fs::remove_file(&p)?;
            r.deleted_file = Some(p);
        } else if fs::symlink_metadata(target).is_ok() {
            r.kept_file = Some(target.to_path_buf());
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After a move whose later steps failed, someone re-created the source name:
    /// the moved file must survive, never be deleted as a "copy".
    #[test]
    fn move_rollback_never_deletes_the_only_copy() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("A.AppImage");
        let target = d.path().join("apps/A.AppImage");
        fs::create_dir(d.path().join("apps")).unwrap();
        fs::write(&target, b"only copy").unwrap();
        fs::write(&src, b"").unwrap(); // re-created by someone else
        rollback(Placement::Move, &src, &target);
        assert_eq!(fs::read(&target).unwrap(), b"only copy");
        assert_eq!(fs::read(&src).unwrap(), b"");
        // source name free: the file goes back
        fs::remove_file(&src).unwrap();
        rollback(Placement::Move, &src, &target);
        assert_eq!(fs::read(&src).unwrap(), b"only copy");
        assert!(!target.exists());
    }
}
