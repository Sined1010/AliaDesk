// SPDX-License-Identifier: GPL-3.0-or-later
//! Safe file operations: atomic writes that never overwrite silently, copy/move
//! (also across devices), symlink rejection and removal of managed files only.
use super::{
    entry::MANAGED_KEY,
    error::{CoreError, Result},
};
use freedesktop_desktop_entry::DesktopEntry;
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, ErrorKind, Seek, SeekFrom, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overwrite {
    Never,
    Confirmed,
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn parent_of(p: &Path) -> &Path {
    match p.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    }
}

fn tmp_in(dir: &Path) -> PathBuf {
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".aliadesk-tmp-{}-{n}", std::process::id()))
}

/// fsync a directory; filesystems that cannot do it (InvalidInput/Unsupported) are tolerated.
fn sync_dir(dir: &Path) -> io::Result<()> {
    match File::open(dir).and_then(|d| d.sync_all()) {
        Err(e) if matches!(e.kind(), ErrorKind::InvalidInput | ErrorKind::Unsupported) => Ok(()),
        r => r,
    }
}

/// Fill a temp file next to `target`, then publish it by link (Never) or rename (Confirmed).
/// `fill` may run twice (hard-link fallback), so it must be repeatable.
fn publish(
    target: &Path,
    mode: u32,
    ow: Overwrite,
    fill: impl Fn(&mut File) -> io::Result<()>,
) -> Result<()> {
    let dir = parent_of(target);
    let tmp = tmp_in(dir);
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let res = (|| -> Result<()> {
        fill(&mut f)?;
        f.sync_all()?;
        f.set_permissions(fs::Permissions::from_mode(mode))?;
        match ow {
            Overwrite::Confirmed => fs::rename(&tmp, target)?,
            Overwrite::Never => match fs::hard_link(&tmp, target) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    return Err(CoreError::Exists(target.to_path_buf()));
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::Unsupported | ErrorKind::PermissionDenied
                    ) =>
                {
                    fs::remove_file(&tmp)?;
                    create_direct(target, mode, &fill)?;
                }
                Err(e) => return Err(e.into()),
            },
        }
        Ok(())
    })();
    // After a rename (or the fallback) the temp is already gone: NotFound is fine.
    let rm = fs::remove_file(&tmp);
    res?;
    if let Err(e) = rm
        && e.kind() != ErrorKind::NotFound
    {
        return Err(e.into());
    }
    Ok(sync_dir(dir)?)
}

/// Fallback for filesystems without hard links: still refuses to overwrite.
fn create_direct(
    target: &Path,
    mode: u32,
    fill: &impl Fn(&mut File) -> io::Result<()>,
) -> Result<()> {
    let mut f = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(target)
    {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            return Err(CoreError::Exists(target.to_path_buf()));
        }
        Err(e) => return Err(e.into()),
    };
    let r = fill(&mut f)
        .and_then(|()| f.sync_all())
        .and_then(|()| f.set_permissions(fs::Permissions::from_mode(mode)));
    if let Err(e) = r {
        let _ = fs::remove_file(target); // we created it just now
        return Err(e.into());
    }
    Ok(())
}

pub fn write_atomic(target: &Path, data: &[u8], mode: u32, ow: Overwrite) -> Result<()> {
    publish(target, mode, ow, |f| f.write_all(data))
}

/// Create `dir` (0o755, non-recursive) if missing and check it is a real, own, non-world-writable directory.
pub fn ensure_dir(dir: &Path, home: &Path) -> Result<PathBuf> {
    match fs::symlink_metadata(dir) {
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {
            match DirBuilder::new().mode(0o755).create(dir) {
                Ok(()) => fs::set_permissions(dir, fs::Permissions::from_mode(0o755))?,
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e.into()),
                Err(_) => {}
            }
        }
        Err(e) => return Err(e.into()),
    }
    let m = fs::symlink_metadata(dir)?;
    if m.file_type().is_symlink() {
        return Err(CoreError::UnsafePath(format!(
            "symlinked folder: {}",
            dir.display()
        )));
    }
    if !m.is_dir() {
        return Err(CoreError::Invalid(format!(
            "not a folder: {}",
            dir.display()
        )));
    }
    if m.uid() != fs::metadata(home)?.uid() {
        return Err(CoreError::UnsafePath(format!(
            "foreign owner: {}",
            dir.display()
        )));
    }
    if m.mode() & 0o002 != 0 {
        return Err(CoreError::UnsafePath(format!(
            "world-writable: {}",
            dir.display()
        )));
    }
    Ok(fs::canonicalize(dir)?)
}

pub fn copy_into(src: &Path, dst: &Path, ow: Overwrite) -> Result<()> {
    let (f, m) = open_checked(src)?;
    copy_from(&f, &m, dst, ow)
}

/// Copy from an already checked descriptor, so a renamed or swapped source name cannot
/// redirect what is read.
fn copy_from(src: &File, m: &fs::Metadata, dst: &Path, ow: Overwrite) -> Result<()> {
    // never carry setuid/setgid or group/other write (e.g. 0777 from an NTFS stick) along
    let mode = m.mode() & 0o755;
    publish(dst, mode, ow, |f| {
        let mut r = src;
        r.seek(SeekFrom::Start(0))?; // `publish` may fill twice
        io::copy(&mut r, f).map(|_| ())
    })
}

/// Moves `src` into the folder of `dst`. Only a file owned by that folder's owner is moved
/// as the same inode; anything else is copied, so the result never stays writable by its
/// former owner.
pub fn move_into(src: &Path, dst: &Path, ow: Overwrite) -> Result<()> {
    let owner = fs::metadata(parent_of(dst))?.uid();
    move_with(
        src,
        dst,
        ow,
        owner,
        |a, b| fs::hard_link(a, b),
        |a, b| fs::rename(a, b),
    )
}

pub(crate) fn move_with(
    src: &Path,
    dst: &Path,
    ow: Overwrite,
    owner: u32,
    link: impl Fn(&Path, &Path) -> io::Result<()>,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<()> {
    let (sf, m0) = open_checked(src)?;
    let own = m0.uid() == owner;
    // link(2) does not follow a swapped-in symlink, so check that the checked file landed
    let landed = |p: &Path| {
        fs::symlink_metadata(p)
            .is_ok_and(|m| m.is_file() && m.dev() == m0.dev() && m.ino() == m0.ino())
    };
    let changed = || CoreError::UnsafePath(format!("changed while in use: {}", src.display()));
    let fallback = |e: &io::Error| {
        matches!(
            e.kind(),
            ErrorKind::CrossesDevices | ErrorKind::Unsupported | ErrorKind::PermissionDenied
        )
    };
    match ow {
        Overwrite::Never => match if own {
            link(src, dst)
        } else {
            Err(ErrorKind::Unsupported.into())
        } {
            Ok(()) if landed(dst) => sync_dir(parent_of(dst))?,
            Ok(()) => {
                let _ = fs::remove_file(dst); // the link we just made
                return Err(changed());
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                return Err(CoreError::Exists(dst.to_path_buf()));
            }
            Err(e) if fallback(&e) => copy_from(&sf, &m0, dst, Overwrite::Never)?,
            Err(e) => return Err(e.into()),
        },
        Overwrite::Confirmed => {
            // Stage beside dst: the old dst is only replaced once the staged file is checked
            // and src is really gone. A dst that is a folder would make the final rename fail
            // after src is deleted.
            if fs::symlink_metadata(dst).is_ok_and(|m| m.is_dir()) {
                return Err(CoreError::Invalid(format!(
                    "is a folder: {}",
                    dst.display()
                )));
            }
            let tmp = tmp_in(parent_of(dst));
            match if own {
                link(src, &tmp)
            } else {
                Err(ErrorKind::Unsupported.into())
            } {
                Ok(()) if landed(&tmp) => {}
                Ok(()) => {
                    let _ = fs::remove_file(&tmp);
                    return Err(changed());
                }
                Err(e) if fallback(&e) => copy_from(&sf, &m0, &tmp, Overwrite::Never)?,
                Err(e) => return Err(e.into()),
            }
            let gone = fs::remove_file(src);
            if let Err(e) = &gone
                && fs::symlink_metadata(src).is_ok()
            {
                let _ = fs::remove_file(&tmp); // src keeps the data, old dst untouched
                return Err(io::Error::new(e.kind(), e.to_string()).into());
            }
            if let Err(e) = rename(&tmp, dst) {
                // src is gone: tmp holds the only copy, so it stays and the user learns where
                return Err(CoreError::Kept {
                    path: tmp,
                    reason: Box::new(e.into()),
                });
            }
            sync_dir(parent_of(dst))?;
            gone?; // src vanished on its own: dst is published, still report it
            return tighten(dst);
        }
    }
    // dst is new and complete, never src itself (same path fails as Exists).
    // If src stays (e.g. read-only medium), drop dst so no second copy is left behind;
    // src keeps the data. If src is gone anyway, dst is the only copy and stays.
    if let Err(e) = fs::remove_file(src) {
        if fs::symlink_metadata(src).is_ok() {
            let _ = fs::remove_file(dst);
        }
        return Err(e.into());
    }
    tighten(dst)
}

/// A moved inode keeps its mode: trim it like `copy_into` does.
fn tighten(p: &Path) -> Result<()> {
    let (f, m) = open_checked(p)?;
    let m = m.mode() & 0o7777;
    if m & !0o755 != 0 {
        f.set_permissions(fs::Permissions::from_mode(m & 0o755))?;
    }
    Ok(())
}

/// Metadata of a regular file; symlinks are `UnsafePath`, anything else `Invalid`.
pub fn reject_symlink(path: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    if m.file_type().is_symlink() {
        return Err(CoreError::UnsafePath(format!(
            "symlink: {}",
            path.display()
        )));
    }
    if !m.is_file() {
        return Err(CoreError::Invalid(format!(
            "not a regular file: {}",
            path.display()
        )));
    }
    Ok(m)
}

/// Opens the regular file at `path` and checks it is the one `reject_symlink` saw, so a name
/// swapped for a symlink (or another file) between check and use is refused.
pub fn open_checked(path: &Path) -> Result<(File, fs::Metadata)> {
    let before = reject_symlink(path)?;
    open_as(path, &before)
}

/// shortcut: a name swapped for a FIFO after the check makes this open block; open with
/// O_NONBLOCK once a libc dependency is acceptable.
pub(crate) fn open_as(path: &Path, before: &fs::Metadata) -> Result<(File, fs::Metadata)> {
    let f = File::open(path)?;
    let m = f.metadata()?;
    if !m.is_file() || m.dev() != before.dev() || m.ino() != before.ino() {
        return Err(CoreError::UnsafePath(format!(
            "changed while in use: {}",
            path.display()
        )));
    }
    Ok((f, m))
}

/// Adds execute permission where read permission exists (0600 -> 0700, 0644 -> 0755),
/// through the descriptor, so the file that was checked is the one that changes.
pub(crate) fn add_exec(f: &File, m: &fs::Metadata) -> Result<()> {
    let mode = m.mode() & 0o777;
    Ok(f.set_permissions(fs::Permissions::from_mode(mode | ((mode & 0o444) >> 2)))?)
}

/// chmod +x on a regular file; symlinks are refused, so their target is never touched.
pub fn make_executable(path: &Path) -> Result<()> {
    let (f, m) = open_checked(path)?;
    add_exec(&f, &m)
}

/// Reads the marker with the same parser COSMIC uses, so both always agree.
pub fn is_managed(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    DesktopEntry::from_str(path, &text, None::<&[&str]>)
        .is_ok_and(|e| e.desktop_entry(MANAGED_KEY) == Some("true"))
}

pub fn remove_managed(path: &Path) -> Result<()> {
    reject_symlink(path)?;
    if !is_managed(path) {
        return Err(CoreError::NotManaged(path.to_path_buf()));
    }
    Ok(fs::remove_file(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    fn no_tmp_left(dir: &Path) -> bool {
        fs::read_dir(dir).unwrap().all(|e| {
            !e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".aliadesk-tmp-")
        })
    }

    fn mode_of(p: &Path) -> u32 {
        fs::metadata(p).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn write_never_does_not_overwrite() {
        let d = tempdir().unwrap();
        let t = d.path().join("a.desktop");
        fs::write(&t, "old").unwrap();
        let r = write_atomic(&t, b"new", 0o755, Overwrite::Never);
        assert!(matches!(r, Err(CoreError::Exists(p)) if p == t));
        assert_eq!(fs::read_to_string(&t).unwrap(), "old");
        assert!(no_tmp_left(d.path()));
    }

    #[test]
    fn write_never_creates_new() {
        let d = tempdir().unwrap();
        let t = d.path().join("a.desktop");
        write_atomic(&t, b"new", 0o644, Overwrite::Never).unwrap();
        assert_eq!(fs::read_to_string(&t).unwrap(), "new");
        assert_eq!(mode_of(&t), 0o644);
        assert!(no_tmp_left(d.path()));
    }

    #[test]
    fn write_confirmed_overwrites() {
        let d = tempdir().unwrap();
        let t = d.path().join("a.desktop");
        fs::write(&t, "old").unwrap();
        write_atomic(&t, b"new", 0o755, Overwrite::Confirmed).unwrap();
        assert_eq!(fs::read_to_string(&t).unwrap(), "new");
        assert!(no_tmp_left(d.path()));
    }

    #[test]
    fn write_sets_mode_0755() {
        let d = tempdir().unwrap();
        let t = d.path().join("a.desktop");
        write_atomic(&t, b"x", 0o755, Overwrite::Never).unwrap();
        assert_eq!(mode_of(&t), 0o755);
    }

    #[test]
    fn write_missing_dir_errors_without_leftovers() {
        let d = tempdir().unwrap();
        let t = d.path().join("nope/a.desktop");
        assert!(matches!(
            write_atomic(&t, b"x", 0o644, Overwrite::Never),
            Err(CoreError::Io(_))
        ));
        assert!(no_tmp_left(d.path()));
    }

    #[test]
    fn copy_keeps_mode_and_bytes() {
        let d = tempdir().unwrap();
        let s = d.path().join("s.AppImage");
        let t = d.path().join("t.AppImage");
        fs::write(&s, b"data").unwrap();
        fs::set_permissions(&s, fs::Permissions::from_mode(0o750)).unwrap();
        copy_into(&s, &t, Overwrite::Never).unwrap();
        assert_eq!(fs::read(&t).unwrap(), b"data");
        assert_eq!(mode_of(&t), 0o750);
        assert!(s.exists());
        assert!(matches!(
            copy_into(&s, &t, Overwrite::Never),
            Err(CoreError::Exists(_))
        ));
        assert!(no_tmp_left(d.path()));
    }

    fn uid_of(p: &Path) -> u32 {
        fs::metadata(p).unwrap().uid()
    }

    fn exdev(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::from(ErrorKind::CrossesDevices))
    }

    fn ren(a: &Path, b: &Path) -> io::Result<()> {
        fs::rename(a, b)
    }

    #[test]
    fn move_exdev_falls_back_to_copy() {
        let d = tempdir().unwrap();
        let s = d.path().join("s");
        let t = d.path().join("t");
        fs::write(&s, b"bytes").unwrap();
        move_with(&s, &t, Overwrite::Never, uid_of(d.path()), exdev, ren).unwrap();
        assert_eq!(fs::read(&t).unwrap(), b"bytes");
        assert!(!s.exists());
        assert!(no_tmp_left(d.path()));
    }

    /// src vanished on its own (concurrent delete, NFS): dst is the only copy and must stay.
    #[test]
    fn move_keeps_dst_when_src_is_already_gone() {
        let d = tempdir().unwrap();
        let s = d.path().join("s");
        let t = d.path().join("t");
        fs::write(&s, b"only").unwrap();
        let link = |a: &Path, b: &Path| {
            fs::hard_link(a, b)?;
            fs::remove_file(a)
        };
        let r = move_with(&s, &t, Overwrite::Never, uid_of(d.path()), link, ren);
        assert!(matches!(r, Err(CoreError::Io(e)) if e.kind() == ErrorKind::NotFound));
        assert_eq!(fs::read(&t).unwrap(), b"only");
    }

    /// Confirmed move across devices from a source we may not delete: the old dst survives.
    #[test]
    fn confirmed_exdev_move_keeps_old_dst_when_src_stays() {
        let d = tempdir().unwrap();
        let ro = d.path().join("ro");
        fs::create_dir(&ro).unwrap();
        let s = ro.join("s");
        let t = d.path().join("t");
        fs::write(&s, b"new").unwrap();
        fs::write(&t, b"old").unwrap();
        fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
        let r = move_with(&s, &t, Overwrite::Confirmed, uid_of(d.path()), exdev, ren);
        fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
        if r.is_ok() {
            return; // running as root: the read-only folder did not stop the delete
        }
        assert_eq!(fs::read(&t).unwrap(), b"old");
        assert_eq!(fs::read(&s).unwrap(), b"new");
        assert!(no_tmp_left(d.path()));
    }

    /// The source is gone by then, so the error must lead to the only copy.
    #[test]
    fn failed_last_step_of_a_move_names_the_kept_file() {
        let d = tempdir().unwrap();
        let (s, t) = (d.path().join("s"), d.path().join("t"));
        fs::write(&s, b"only").unwrap();
        let fail = |_: &Path, _: &Path| Err(ErrorKind::PermissionDenied.into());
        let link = |a: &Path, b: &Path| fs::hard_link(a, b);
        let r = move_with(&s, &t, Overwrite::Confirmed, uid_of(d.path()), link, fail);
        let Err(CoreError::Kept { path, .. }) = r else {
            panic!("{r:?}");
        };
        assert_eq!(fs::read(path).unwrap(), b"only");
    }

    #[test]
    fn confirmed_move_onto_folder_keeps_src() {
        let d = tempdir().unwrap();
        let s = d.path().join("s");
        let t = d.path().join("t");
        fs::write(&s, b"only").unwrap();
        fs::create_dir(&t).unwrap();
        let r = move_with(&s, &t, Overwrite::Confirmed, uid_of(d.path()), exdev, ren);
        assert!(matches!(r, Err(CoreError::Invalid(_))));
        assert_eq!(fs::read(&s).unwrap(), b"only");
        assert!(no_tmp_left(d.path()));
    }

    #[test]
    fn confirmed_move_replaces_dst_same_fs_and_exdev() {
        for cross in [false, true] {
            let d = tempdir().unwrap();
            let s = d.path().join("s");
            let t = d.path().join("t");
            fs::write(&s, b"new").unwrap();
            fs::write(&t, b"old").unwrap();
            let ino = fs::metadata(&s).unwrap().ino();
            let link = |a: &Path, b: &Path| {
                if cross {
                    exdev(a, b)
                } else {
                    fs::hard_link(a, b)
                }
            };
            move_with(&s, &t, Overwrite::Confirmed, uid_of(d.path()), link, ren).unwrap();
            assert_eq!(fs::read(&t).unwrap(), b"new");
            assert_eq!(fs::metadata(&t).unwrap().ino() == ino, !cross);
            assert!(!s.exists());
            assert!(no_tmp_left(d.path()));
        }
    }

    /// A file owned by someone other than the folder owner is copied, never moved as is,
    /// so its former owner cannot rewrite what the launcher runs.
    #[test]
    fn foreign_owned_source_is_copied() {
        for ow in [Overwrite::Never, Overwrite::Confirmed] {
            let d = tempdir().unwrap();
            let s = d.path().join("s");
            let t = d.path().join("t");
            fs::write(&s, b"data").unwrap();
            let ino = fs::metadata(&s).unwrap().ino();
            let other = uid_of(d.path()).wrapping_add(1);
            let link = |_: &Path, _: &Path| -> io::Result<()> { unreachable!() };
            move_with(&s, &t, ow, other, link, ren).unwrap();
            assert_eq!(fs::read(&t).unwrap(), b"data");
            assert_ne!(fs::metadata(&t).unwrap().ino(), ino);
            assert!(!s.exists());
        }
    }

    /// The name was swapped after the check: what got linked is not the checked file.
    #[test]
    fn swapped_source_is_refused() {
        for ow in [Overwrite::Never, Overwrite::Confirmed] {
            let d = tempdir().unwrap();
            let s = d.path().join("s");
            let t = d.path().join("t");
            let victim = d.path().join("victim");
            fs::write(&s, b"decoy").unwrap();
            fs::write(&victim, b"private").unwrap();
            fs::write(&t, b"old").unwrap();
            if ow == Overwrite::Never {
                fs::remove_file(&t).unwrap();
            }
            let link = |_: &Path, b: &Path| std::os::unix::fs::symlink(&victim, b);
            let r = move_with(&s, &t, ow, uid_of(d.path()), link, ren);
            assert!(matches!(r, Err(CoreError::UnsafePath(_))));
            assert_eq!(fs::read(&s).unwrap(), b"decoy");
            if ow == Overwrite::Confirmed {
                assert_eq!(fs::read(&t).unwrap(), b"old");
            } else {
                assert!(fs::symlink_metadata(&t).is_err());
            }
            assert!(no_tmp_left(d.path()));
        }
    }

    #[test]
    fn open_as_refuses_another_file() {
        let d = tempdir().unwrap();
        let a = d.path().join("a");
        let b = d.path().join("b");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        let before = reject_symlink(&a).unwrap();
        assert!(matches!(
            open_as(&b, &before),
            Err(CoreError::UnsafePath(_))
        ));
        assert!(open_as(&a, &before).is_ok());
    }

    #[test]
    fn move_and_copy_trim_loose_modes() {
        let d = tempdir().unwrap();
        let s = d.path().join("s");
        fs::write(&s, b"x").unwrap();
        fs::set_permissions(&s, fs::Permissions::from_mode(0o4777)).unwrap();
        copy_into(&s, &d.path().join("c"), Overwrite::Never).unwrap();
        assert_eq!(mode_of(&d.path().join("c")), 0o755);
        move_into(&s, &d.path().join("m"), Overwrite::Never).unwrap();
        assert_eq!(mode_of(&d.path().join("m")), 0o755);
    }

    #[test]
    fn move_never_existing_dst_keeps_src() {
        let d = tempdir().unwrap();
        let s = d.path().join("s");
        let t = d.path().join("t");
        fs::write(&s, b"src").unwrap();
        fs::write(&t, b"dst").unwrap();
        assert!(matches!(
            move_into(&s, &t, Overwrite::Never),
            Err(CoreError::Exists(_))
        ));
        assert_eq!(fs::read(&s).unwrap(), b"src");
        assert_eq!(fs::read(&t).unwrap(), b"dst");
    }

    #[test]
    fn move_never_plain_and_confirmed() {
        let d = tempdir().unwrap();
        let s = d.path().join("s");
        let t = d.path().join("t");
        fs::write(&s, b"1").unwrap();
        move_into(&s, &t, Overwrite::Never).unwrap();
        assert!(!s.exists());
        assert_eq!(fs::read(&t).unwrap(), b"1");
        fs::write(&s, b"2").unwrap();
        move_into(&s, &t, Overwrite::Confirmed).unwrap();
        assert!(!s.exists());
        assert_eq!(fs::read(&t).unwrap(), b"2");
    }

    #[test]
    fn move_rejects_symlink_source() {
        let d = tempdir().unwrap();
        let real = d.path().join("real");
        let s = d.path().join("s");
        fs::write(&real, b"x").unwrap();
        symlink(&real, &s).unwrap();
        assert!(matches!(
            move_into(&s, &d.path().join("t"), Overwrite::Never),
            Err(CoreError::UnsafePath(_))
        ));
    }

    #[test]
    fn ensure_dir_creates_0755() {
        let d = tempdir().unwrap();
        let t = d.path().join("Applications");
        let got = ensure_dir(&t, d.path()).unwrap();
        assert_eq!(got, fs::canonicalize(&t).unwrap());
        assert_eq!(mode_of(&t), 0o755);
        assert!(ensure_dir(&t, d.path()).is_ok());
    }

    #[test]
    fn ensure_dir_missing_parent_is_io() {
        let d = tempdir().unwrap();
        assert!(matches!(
            ensure_dir(&d.path().join("a/b"), d.path()),
            Err(CoreError::Io(_))
        ));
    }

    #[test]
    fn ensure_dir_rejects_symlinked_dir() {
        let d = tempdir().unwrap();
        let real = d.path().join("real");
        fs::create_dir(&real).unwrap();
        let l = d.path().join("link");
        symlink(&real, &l).unwrap();
        assert!(matches!(
            ensure_dir(&l, d.path()),
            Err(CoreError::UnsafePath(_))
        ));
    }

    #[test]
    fn ensure_dir_rejects_world_writable() {
        let d = tempdir().unwrap();
        let w = d.path().join("w");
        fs::create_dir(&w).unwrap();
        fs::set_permissions(&w, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(matches!(
            ensure_dir(&w, d.path()),
            Err(CoreError::UnsafePath(_))
        ));
    }

    #[test]
    fn ensure_dir_rejects_regular_file() {
        let d = tempdir().unwrap();
        let f = d.path().join("f");
        fs::write(&f, b"x").unwrap();
        assert!(matches!(
            ensure_dir(&f, d.path()),
            Err(CoreError::Invalid(_))
        ));
    }

    #[test]
    fn reject_symlink_kinds() {
        let d = tempdir().unwrap();
        let f = d.path().join("f");
        fs::write(&f, b"x").unwrap();
        let l = d.path().join("l");
        symlink(&f, &l).unwrap();
        assert!(reject_symlink(&f).unwrap().is_file());
        assert!(matches!(reject_symlink(&l), Err(CoreError::UnsafePath(_))));
        assert!(matches!(
            reject_symlink(d.path()),
            Err(CoreError::Invalid(_))
        ));
    }

    fn managed(content: &str) -> bool {
        let d = tempdir().unwrap();
        let f = d.path().join("x.desktop");
        fs::write(&f, content).unwrap();
        is_managed(&f)
    }

    #[test]
    fn is_managed_cases() {
        assert!(managed(
            "[Desktop Entry]\nName=a\nX-AliaDesk-Managed=true\n"
        ));
        assert!(managed("[Desktop Entry]\n X-AliaDesk-Managed = true\n"));
        assert!(managed("[Desktop Entry]\r\nX-AliaDesk-Managed=true\r\n"));
        assert!(!managed("[Desktop Entry]\nX-AliaDesk-Managed=false\n"));
        assert!(!managed("[Desktop Entry]\nX-AliaDesk-Managed=true \n"));
        assert!(!managed("[Desktop Entry]\nName=a\n"));
        assert!(!managed(
            "X-AliaDesk-Managed=true\n[Desktop Entry]\nName=a\n"
        ));
        assert!(!managed(
            "[Desktop Entry]\nName=a\n[Desktop Action x]\nX-AliaDesk-Managed=true\n"
        ));
        // duplicate groups merge last-wins in the parser
        assert!(!managed(
            "[Desktop Entry]\nX-AliaDesk-Managed=true\n[Desktop Entry]\nX-AliaDesk-Managed=false\n"
        ));
        // the parser rejects an indented "[...]" line, so the file is not managed
        assert!(!managed(
            "[Desktop Entry]\n [Desktop Action x]\nX-AliaDesk-Managed=true\n"
        ));
    }

    #[test]
    fn is_managed_unreadable_or_binary() {
        let d = tempdir().unwrap();
        assert!(!is_managed(&d.path().join("missing")));
        let f = d.path().join("bin");
        fs::write(&f, [0xff, 0xfe, 0x00]).unwrap();
        assert!(!is_managed(&f));
    }

    #[test]
    fn remove_managed_removes_own() {
        let d = tempdir().unwrap();
        let f = d.path().join("x.desktop");
        fs::write(&f, "[Desktop Entry]\nX-AliaDesk-Managed=true\n").unwrap();
        remove_managed(&f).unwrap();
        assert!(!f.exists());
    }

    #[test]
    fn remove_managed_refuses_foreign() {
        let d = tempdir().unwrap();
        let f = d.path().join("x.desktop");
        fs::write(&f, "[Desktop Entry]\nName=a\n").unwrap();
        assert!(matches!(remove_managed(&f), Err(CoreError::NotManaged(_))));
        assert!(f.exists());
    }

    #[test]
    fn remove_managed_refuses_symlink() {
        let d = tempdir().unwrap();
        let f = d.path().join("x.desktop");
        fs::write(&f, "[Desktop Entry]\nX-AliaDesk-Managed=true\n").unwrap();
        let l = d.path().join("l.desktop");
        symlink(&f, &l).unwrap();
        assert!(matches!(remove_managed(&l), Err(CoreError::UnsafePath(_))));
        assert!(f.exists() && l.symlink_metadata().is_ok());
    }

    #[test]
    fn create_direct_refuses_existing_and_dangling_symlink() {
        let d = tempdir().unwrap();
        let t = d.path().join("t");
        fs::write(&t, "old").unwrap();
        let fill = |f: &mut File| f.write_all(b"new");
        assert!(matches!(
            create_direct(&t, 0o644, &fill),
            Err(CoreError::Exists(_))
        ));
        assert_eq!(fs::read_to_string(&t).unwrap(), "old");
        let l = d.path().join("l");
        symlink(d.path().join("nowhere"), &l).unwrap();
        assert!(matches!(
            create_direct(&l, 0o644, &fill),
            Err(CoreError::Exists(_))
        ));
        assert!(!d.path().join("nowhere").exists());
    }

    #[test]
    fn make_executable_adds_x_only_and_refuses_symlinks() {
        let d = tempdir().unwrap();
        let f = d.path().join("run.sh");
        fs::write(&f, b"#!/bin/sh\n").unwrap();
        for (before, after) in [(0o600, 0o700), (0o644, 0o755), (0o640, 0o750)] {
            fs::set_permissions(&f, fs::Permissions::from_mode(before)).unwrap();
            make_executable(&f).unwrap();
            assert_eq!(mode_of(&f), after);
        }
        let real = d.path().join("real");
        fs::write(&real, b"x").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
        let l = d.path().join("l");
        symlink(&real, &l).unwrap();
        assert!(matches!(make_executable(&l), Err(CoreError::UnsafePath(_))));
        assert_eq!(mode_of(&real), 0o600, "symlink target untouched");
        assert!(matches!(
            make_executable(d.path()),
            Err(CoreError::Invalid(_))
        ));
    }

    #[test]
    fn create_direct_sets_mode_and_cleans_on_failure() {
        let d = tempdir().unwrap();
        let t = d.path().join("t");
        create_direct(&t, 0o755, &|f: &mut File| f.write_all(b"x")).unwrap();
        assert_eq!(mode_of(&t), 0o755);
        assert_eq!(fs::read(&t).unwrap(), b"x");
        let u = d.path().join("u");
        let r = create_direct(&u, 0o644, &|_: &mut File| Err(io::Error::other("boom")));
        assert!(matches!(r, Err(CoreError::Io(_))));
        assert!(!u.exists());
    }
}
