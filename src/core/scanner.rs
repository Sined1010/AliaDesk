// SPDX-License-Identifier: GPL-3.0-or-later
//! Finds installed apps in all XDG application dirs. RAM only, nothing is executed.
use crate::core::entry::{APPIMAGE_KEY, AppEntry, Format};
use crate::core::paths::{XdgDirs, desktop_file_id};
use freedesktop_desktop_entry::DesktopEntry;
use std::collections::HashSet;
use std::fs;
use std::panic::catch_unwind;
use std::path::Path;

/// Scans every app dir in priority order; the first occurrence of an ID wins.
pub fn scan(dirs: &XdgDirs, locales: &[String]) -> Vec<AppEntry> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for dir in dirs.app_dirs() {
        let mut files = Vec::new();
        collect(&dir, &mut files);
        files.sort();
        for file in files {
            let Some(id) = desktop_file_id(&dir, &file) else {
                continue;
            };
            if seen.contains(&id) {
                continue;
            }
            // The library panics on some broken files: skip only that one.
            let entry = catch_unwind(|| read(&file, &id, dirs, locales));
            let Some(entry) = entry.ok().flatten() else {
                continue;
            };
            seen.insert(id);
            out.extend(entry);
        }
    }
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// `None`: broken. `Some(None)`: valid, but no application; it still hides others of its ID.
fn read(file: &Path, id: &str, dirs: &XdgDirs, locales: &[String]) -> Option<Option<AppEntry>> {
    let de = DesktopEntry::from_path(file, Some(locales)).ok()?;
    if de.type_() != Some("Application") {
        return Some(None);
    }
    let name = de.name(locales).map(|n| n.into_owned()).unwrap_or_else(|| {
        file.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    Some(Some(AppEntry {
        format: detect_format(file, &de, dirs),
        comment: de.comment(locales).map(|c| c.into_owned()),
        icon: de.icon().map(str::to_owned),
        hidden: de.no_display() || de.hidden() || for_other_desktops(&de, &dirs.desktops),
        id: id.to_owned(),
        name,
        path: file.to_owned(),
    }))
}

/// `OnlyShowIn` and `NotShowIn`, as the app menu reads them. Unknown desktop: never.
fn for_other_desktops(de: &DesktopEntry, desktops: &[String]) -> bool {
    let ours = |list: Vec<&str>| list.iter().any(|n| desktops.iter().any(|d| d == n));
    !desktops.is_empty()
        && (de.only_show_in().is_some_and(|l| !ours(l)) || de.not_show_in().is_some_and(ours))
}

/// IDs of every `.desktop` file in the app dirs, hidden and broken ones included.
pub fn installed_ids(dirs: &XdgDirs) -> HashSet<String> {
    let mut ids = HashSet::new();
    for dir in dirs.app_dirs() {
        let mut files = Vec::new();
        collect(&dir, &mut files);
        ids.extend(files.iter().filter_map(|f| desktop_file_id(&dir, f)));
    }
    ids
}

/// Recursive `*.desktop` walk; symlinked files are followed, symlinked dirs are not entered.
pub(super) fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            collect(&p, out);
        } else if (ft.is_file() || (ft.is_symlink() && fs::metadata(&p).is_ok_and(|m| m.is_file())))
            && p.extension().is_some_and(|x| x == "desktop")
        {
            out.push(p);
        }
    }
}

/// Order: Flatpak, Snap, AppImage, User, System.
pub fn detect_format(path: &Path, entry: &DesktopEntry, dirs: &XdgDirs) -> Format {
    if path.to_string_lossy().contains("/flatpak/exports/") || entry.flatpak().is_some() {
        return Format::Flatpak;
    }
    if path.starts_with("/var/lib/snapd/") || entry.desktop_entry("X-SnapInstanceName").is_some() {
        return Format::Snap;
    }
    let appimage_key = entry
        .groups
        .desktop_entry()
        .is_some_and(|g| g.0.keys().any(|k| k.starts_with("X-AppImage-")));
    let appimage_exec = entry
        .exec()
        .and_then(first_token)
        .is_some_and(|t| t.to_lowercase().ends_with(".appimage"));
    // our marker also covers in-place imports whose file name lacks `.AppImage`
    let ours = entry.desktop_entry(APPIMAGE_KEY) == Some("true");
    if appimage_key || appimage_exec || ours {
        return Format::AppImage;
    }
    if path.starts_with(&dirs.data_home) {
        Format::User
    } else {
        Format::System
    }
}

/// First Exec token; a leading `"` runs to the next unescaped `"`.
fn first_token(exec: &str) -> Option<String> {
    let Some(rest) = exec.trim_start().strip_prefix('"') else {
        return exec.split_whitespace().next().map(str::to_owned);
    };
    let mut tok = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => tok.extend(chars.next()),
            _ => tok.push(c),
        }
    }
    Some(tok)
}
