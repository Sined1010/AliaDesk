// SPDX-License-Identifier: GPL-3.0-or-later
//! AppImage lifecycle. Files are inspected for their header and optional icon, never executed.
use super::{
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
        _ => {
            let name = src
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| CoreError::Invalid("file name".into()))?;
            Some(appimage_file_name(name)?)
        }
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
        Some(n) => {
            let t = ensure_dir(appimage_dir, &dirs.home)?.join(n);
            if o.overwrite_appimage == Overwrite::Never && fs::symlink_metadata(&t).is_ok() {
                return Err(CoreError::Exists(t));
            }
            t
        }
    };
    let mut entry = entry(&target);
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
            entry.icon = super::appimage_icon::save(&src_file, dirs);
        }
        integration::create(dirs, &entry, o.desktop, o.menu)
    })();
    match created {
        Ok(entries) => Ok(Imported {
            appimage: target,
            entries,
        }),
        Err(e) => {
            // a replaced file is gone already: undoing would also take the new one away
            if !replaced {
                rollback(o.placement, src, &target);
            }
            if o.placement != Placement::InPlace && fs::symlink_metadata(&target).is_ok() {
                // replaced, or could not move it back: say where the AppImage is
                return Err(CoreError::Invalid(format!(
                    "{e}; the AppImage was kept at {}",
                    target.display()
                )));
            }
            Err(e)
        }
    }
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

fn same_path(a: &Path, b: &Path) -> bool {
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
    };
    for m in found
        .iter()
        .filter(|m| scope == RemoveScope::Everything || m.location == Location::Menu)
    {
        integration::remove(dirs, m)?;
        r.entries.push(m.path.clone());
    }
    if scope == RemoveScope::Everything {
        // A symlink, a file outside appimage_dir or no longer an AppImage, or a folder that
        // is foreign or world-writable (the import checks, repeated) is kept, not an error.
        let dir_ok = |home: &Path| {
            matches!((fs::metadata(appimage_dir), fs::metadata(home)),
                (Ok(d), Ok(h)) if d.uid() == h.uid() && d.mode() & 0o002 == 0)
        };
        let deletable = reject_symlink(target)
            .ok()
            .and_then(|_| ensure_inside(appimage_dir, target).ok())
            .filter(|p| dir_ok(&dirs.home) && is_appimage(p).unwrap_or(false));
        if let Some(p) = deletable {
            fs::remove_file(&p)?;
            r.deleted_file = Some(p);
        } else {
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
