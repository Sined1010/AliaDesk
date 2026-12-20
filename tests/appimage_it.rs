// SPDX-License-Identifier: GPL-3.0-or-later
use aliadesk::core::appimage::*;
use aliadesk::core::appimage_icon::preview;
use aliadesk::core::error::CoreError;
use aliadesk::core::fsops::Overwrite;
use aliadesk::core::integration::{Location, list_managed};
use aliadesk::core::paths::XdgDirs;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

struct Fx {
    tmp: tempfile::TempDir,
}

impl Fx {
    fn new() -> Self {
        let f = Self {
            tmp: tempfile::tempdir().unwrap(),
        };
        fs::create_dir_all(f.p("home/Desktop")).unwrap();
        fs::create_dir_all(f.p("home/.local/share/applications")).unwrap();
        fs::create_dir_all(f.p("dl")).unwrap();
        f
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.tmp.path().join(rel)
    }
    fn dirs(&self) -> XdgDirs {
        XdgDirs {
            home: self.p("home"),
            data_home: self.p("home/.local/share"),
            data_dirs: vec![],
            extra_app_dirs: vec![],
            desktop: Some(self.p("home/Desktop")),
        }
    }
    fn ai_dir(&self) -> PathBuf {
        self.p("home/Applications")
    }
    fn image(&self, rel: &str) -> PathBuf {
        let p = self.p(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, fake(2)).unwrap();
        p
    }
}

fn fake(ty: u8) -> Vec<u8> {
    let mut v = b"\x7fELF".to_vec();
    v.extend([2, 1, 1, 0]);
    v.extend([b'A', b'I', ty]);
    v.resize(64, 0);
    v
}

fn opts(pl: Placement) -> ImportOptions {
    ImportOptions {
        placement: pl,
        make_executable: false,
        desktop: true,
        menu: true,
        name: "My App".into(),
        icon: None,
        categories: vec!["Utility".into()],
        overwrite_appimage: Overwrite::Never,
    }
}

fn mode(p: &Path) -> u32 {
    fs::metadata(p).unwrap().permissions().mode() & 0o7777
}

#[test]
fn detects_type2() {
    let f = Fx::new();
    let p = f.p("a.AppImage");
    fs::write(&p, fake(2)).unwrap();
    assert!(is_appimage(&p).unwrap());
    fs::write(&p, fake(1)).unwrap();
    assert!(is_appimage(&p).unwrap());
}

#[test]
fn rejects_plain_elf() {
    let f = Fx::new();
    let p = f.p("a");
    let mut v = fake(2);
    v[8..11].copy_from_slice(&[0; 3]);
    fs::write(&p, v).unwrap();
    assert!(!is_appimage(&p).unwrap());
}

#[test]
fn rejects_text() {
    let f = Fx::new();
    let p = f.p("a");
    fs::write(&p, "hello").unwrap();
    assert!(!is_appimage(&p).unwrap());
    fs::write(&p, "x".repeat(100)).unwrap();
    assert!(!is_appimage(&p).unwrap());
}

#[test]
fn rejects_symlink_source() {
    let f = Fx::new();
    let real = f.image("real.AppImage");
    let l = f.p("l.AppImage");
    symlink(&real, &l).unwrap();
    assert!(is_appimage(&l).is_err());
    assert!(import(&f.dirs(), &f.ai_dir(), &l, &opts(Placement::InPlace)).is_err());
}

#[test]
fn import_move_creates_dir_0755_and_entries() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)).unwrap();
    assert!(!src.exists());
    assert!(r.appimage.exists());
    assert_eq!(mode(&f.ai_dir()), 0o755);
    assert_eq!(r.entries.len(), 2);
    let m = list_managed(&f.dirs());
    assert_eq!(m.len(), 2);
    assert!(
        m.iter()
            .all(|m| m.appimage && m.exec_target.as_deref() == Some(r.appimage.as_path()))
    );
}

#[test]
fn import_copy_keeps_source() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Copy)).unwrap();
    assert!(src.exists() && r.appimage.exists());
    assert_ne!(r.appimage, src);
}

#[test]
fn import_in_place_no_copy() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::InPlace)).unwrap();
    assert_eq!(r.appimage, src);
    assert!(!f.ai_dir().exists());
}

#[test]
fn import_never_overwrites_existing() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    fs::create_dir_all(f.ai_dir()).unwrap();
    let existing = f.ai_dir().join("App.AppImage");
    fs::write(&existing, "old").unwrap();
    let e = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)).unwrap_err();
    assert!(matches!(e, CoreError::Exists(_)));
    assert_eq!(fs::read_to_string(&existing).unwrap(), "old");
    assert!(src.exists());
}

#[test]
fn import_name_with_quotes_and_spaces_roundtrips_exec() {
    let f = Fx::new();
    let src = f.image("dl/My \"Odd\" App.AppImage");
    let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Copy)).unwrap();
    let m = list_managed(&f.dirs());
    assert!(!m.is_empty());
    assert!(
        m.iter()
            .all(|m| m.exec_target.as_deref() == Some(r.appimage.as_path()))
    );
}

#[test]
fn make_executable_sets_0755() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    fs::set_permissions(&src, fs::Permissions::from_mode(0o644)).unwrap();
    let mut o = opts(Placement::Copy);
    o.make_executable = true;
    let r = import(&f.dirs(), &f.ai_dir(), &src, &o).unwrap();
    assert_eq!(mode(&r.appimage), 0o755);
}

#[test]
fn scan_finds_only_unintegrated() {
    let f = Fx::new();
    let a = f.image("dl/A.AppImage");
    import(&f.dirs(), &f.ai_dir(), &a, &opts(Placement::Move)).unwrap();
    fs::write(f.ai_dir().join("B.appimage"), fake(2)).unwrap();
    fs::write(f.ai_dir().join("C.AppImage"), "text").unwrap();
    fs::write(f.ai_dir().join("D.txt"), fake(2)).unwrap();
    symlink(f.ai_dir().join("B.appimage"), f.ai_dir().join("L.AppImage")).unwrap();
    let found = scan_unintegrated(&f.ai_dir(), &list_managed(&f.dirs()));
    assert_eq!(found, vec![f.ai_dir().join("B.appimage")]);
    assert!(scan_unintegrated(&f.p("nope"), &[]).is_empty());
}

#[test]
fn remove_menu_only_keeps_desktop_and_file() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)).unwrap();
    let out = remove(&f.dirs(), &f.ai_dir(), &r.appimage, RemoveScope::MenuOnly).unwrap();
    assert_eq!(out.entries.len(), 1);
    assert!(out.deleted_file.is_none() && out.kept_file.is_none());
    assert!(r.appimage.exists());
    let m = list_managed(&f.dirs());
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].location, Location::Desktop);
}

#[test]
fn remove_everything_deletes_file_inside_dir() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)).unwrap();
    let out = remove(&f.dirs(), &f.ai_dir(), &r.appimage, RemoveScope::Everything).unwrap();
    assert_eq!(out.entries.len(), 2);
    assert_eq!(out.deleted_file, Some(r.appimage.clone()));
    assert!(!r.appimage.exists());
    assert!(list_managed(&f.dirs()).is_empty());
}

#[test]
fn remove_everything_keeps_file_that_is_no_appimage_anymore() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)).unwrap();
    fs::write(&r.appimage, b"swapped").unwrap();
    let out = remove(&f.dirs(), &f.ai_dir(), &r.appimage, RemoveScope::Everything).unwrap();
    assert_eq!(out.kept_file, Some(r.appimage.clone()));
    assert!(r.appimage.exists());
}

#[test]
fn copy_renames_percent_and_equals() {
    let f = Fx::new();
    let src = f.image("dl/My%20App=1.AppImage");
    let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Copy)).unwrap();
    assert_eq!(r.appimage.file_name().unwrap(), "My_20App_1.AppImage");
    assert_eq!(
        planned_target(&f.ai_dir(), &src, Placement::Copy),
        Some(fs::canonicalize(&r.appimage).unwrap())
    );
}

/// Read-only source and a confirmed overwrite on one filesystem: the rename itself fails and
/// the old AppImage stays. The cross-device case is covered in `fsops` with an injected rename.
#[test]
fn confirmed_move_from_readonly_source_keeps_old_file() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    let old = f.image("home/Applications/App.AppImage");
    fs::write(&old, [fake(2), b"old".to_vec()].concat()).unwrap();
    fs::set_permissions(f.p("dl"), fs::Permissions::from_mode(0o555)).unwrap();
    let o = ImportOptions {
        overwrite_appimage: Overwrite::Confirmed,
        ..opts(Placement::Move)
    };
    let r = import(&f.dirs(), &f.ai_dir(), &src, &o);
    fs::set_permissions(f.p("dl"), fs::Permissions::from_mode(0o755)).unwrap();
    if r.is_ok() {
        return; // running as root: the read-only folder did not stop the move
    }
    assert!(fs::read(&old).unwrap().ends_with(b"old"));
    assert!(src.exists());
}

#[test]
fn remove_everything_keeps_file_outside_dir() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::InPlace)).unwrap();
    fs::create_dir_all(f.ai_dir()).unwrap();
    let out = remove(&f.dirs(), &f.ai_dir(), &src, RemoveScope::Everything).unwrap();
    assert_eq!(out.kept_file, Some(src.clone()));
    assert!(out.deleted_file.is_none());
    assert!(src.exists());
    assert!(list_managed(&f.dirs()).is_empty());
}

#[test]
fn remove_everything_keeps_symlink() {
    let f = Fx::new();
    let real = f.image("home/Applications/real.AppImage");
    let link = f.ai_dir().join("L.AppImage");
    symlink(&real, &link).unwrap();
    // entries pointing at the symlink path (hand-built import via in-place is rejected)
    let ne = aliadesk::core::entry::NewEntry {
        kind: aliadesk::core::entry::Kind::AppImage(link.clone()),
        name: "L".into(),
        comment: None,
        icon: None,
        categories: vec![],
        terminal: false,
        workdir: None,
    };
    aliadesk::core::integration::create(&f.dirs(), &ne, false, true).unwrap();
    let out = remove(&f.dirs(), &f.ai_dir(), &link, RemoveScope::Everything).unwrap();
    assert_eq!(out.kept_file, Some(link.clone()));
    assert!(fs::symlink_metadata(&link).is_ok() && real.exists());
}

#[test]
fn remove_everything_refuses_unmanaged_file() {
    let f = Fx::new();
    fs::create_dir_all(f.ai_dir()).unwrap();
    let p = f.ai_dir().join("X.AppImage");
    fs::write(&p, fake(2)).unwrap();
    let e = remove(&f.dirs(), &f.ai_dir(), &p, RemoveScope::Everything).unwrap_err();
    assert!(matches!(e, CoreError::NotManaged(_)));
    assert!(p.exists());
}

#[test]
fn import_precheck_fails_before_move() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    fs::set_permissions(f.p("home/Desktop"), fs::Permissions::from_mode(0o555)).unwrap();
    let e = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move));
    fs::set_permissions(f.p("home/Desktop"), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(e, Err(CoreError::DesktopUnavailable)));
    assert!(src.exists());
    assert!(!f.ai_dir().exists());
}

#[test]
fn import_confirmed_overwrite_with_invalid_name_keeps_old_file() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    fs::create_dir_all(f.ai_dir()).unwrap();
    let existing = f.ai_dir().join("App.AppImage");
    fs::write(&existing, "old").unwrap();
    let mut o = opts(Placement::Copy);
    o.name = String::new();
    o.overwrite_appimage = Overwrite::Confirmed;
    let e = import(&f.dirs(), &f.ai_dir(), &src, &o).unwrap_err();
    assert!(matches!(e, CoreError::Invalid(_)));
    assert_eq!(fs::read_to_string(&existing).unwrap(), "old");
    assert_eq!(fs::read(&src).unwrap(), fake(2));
}

#[test]
fn import_entry_failure_restores_moved_file() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    fs::remove_dir_all(f.p("home/.local/share/applications")).unwrap();
    fs::write(f.p("home/.local/share/applications"), "x").unwrap();
    let mut o = opts(Placement::Move);
    o.desktop = false;
    assert!(import(&f.dirs(), &f.ai_dir(), &src, &o).is_err());
    assert!(src.exists());
    assert!(!f.ai_dir().join("App.AppImage").exists());
}

/// A confirmed replace is not undone when the entries fail: older launchers point at the
/// replaced path, so the new file stays there and the error says so.
#[test]
fn entry_failure_after_confirmed_replace_keeps_the_new_file() {
    for pl in [Placement::Move, Placement::Copy] {
        let f = Fx::new();
        let src = f.image("dl/App.AppImage");
        fs::create_dir_all(f.ai_dir()).unwrap();
        let target = f.ai_dir().join("App.AppImage");
        fs::write(&target, fake(1)).unwrap();
        fs::remove_dir_all(f.p("home/.local/share/applications")).unwrap();
        fs::write(f.p("home/.local/share/applications"), "x").unwrap();
        let mut o = opts(pl);
        o.desktop = false;
        o.overwrite_appimage = Overwrite::Confirmed;
        let e = import(&f.dirs(), &f.ai_dir(), &src, &o).unwrap_err();
        assert!(e.to_string().contains("kept at"), "{pl:?}: {e}");
        assert_eq!(fs::read(&target).unwrap(), fake(2), "{pl:?}");
    }
}

/// "Integrieren" + Move/Copy + "Überschreiben": the file is its own target and must survive.
#[test]
fn confirmed_move_or_copy_onto_itself_keeps_the_file() {
    for pl in [Placement::Move, Placement::Copy] {
        let f = Fx::new();
        let src = f.image("home/Applications/Tool.AppImage");
        let mut o = opts(pl);
        assert!(matches!(
            import(&f.dirs(), &f.ai_dir(), &src, &o),
            Err(CoreError::Exists(_))
        ));
        o.overwrite_appimage = Overwrite::Confirmed;
        let r = import(&f.dirs(), &f.ai_dir(), &src, &o).unwrap();
        assert_eq!(r.appimage, src);
        assert_eq!(fs::read(&src).unwrap(), fake(2), "{pl:?}");
    }
}

#[test]
fn planned_target_matches_the_exists_path() {
    let f = Fx::new();
    let src = f.image("dl/My Tool.AppImage");
    assert_eq!(
        planned_target(&f.ai_dir(), &src, Placement::Copy),
        None,
        "no folder yet"
    );
    import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Copy)).unwrap();
    let Err(CoreError::Exists(shown)) =
        import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move))
    else {
        panic!("expected Exists");
    };
    for pl in [Placement::Move, Placement::Copy] {
        assert_eq!(planned_target(&f.ai_dir(), &src, pl), Some(shown.clone()));
    }
    assert_eq!(planned_target(&f.ai_dir(), &src, Placement::InPlace), None);
    let other = f.image("dl/Other.AppImage");
    assert_ne!(
        planned_target(&f.ai_dir(), &other, Placement::Copy),
        Some(shown)
    );
}

/// The target is complete but the source cannot be removed: no second copy stays behind.
#[test]
fn move_whose_source_cannot_be_removed_leaves_no_copy() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    fs::set_permissions(f.p("dl"), fs::Permissions::from_mode(0o555)).unwrap();
    // root ignores the read-only folder, so the failure cannot be provoked
    let root = fs::write(f.p("dl/probe"), "x").is_ok();
    let r = (!root).then(|| import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)));
    fs::set_permissions(f.p("dl"), fs::Permissions::from_mode(0o755)).unwrap();
    let Some(r) = r else {
        eprintln!("skipped: running as root");
        return;
    };
    assert!(matches!(r, Err(CoreError::Io(_))));
    assert_eq!(fs::read(&src).unwrap(), fake(2));
    assert!(!f.ai_dir().join("App.AppImage").exists());
    assert!(list_managed(&f.dirs()).is_empty());
}

// Minimal Type 2 image with one uncompressed SquashFS file, a 1x1 PNG.
fn with_icon() -> Vec<u8> {
    let mut image = fake(2);
    image[40] = 64;
    let mut sb = [0u8; 96];
    sb[..4].copy_from_slice(b"hsqs");
    sb[4] = 2;
    sb[13] = 16; // 4096 byte blocks
    sb[20] = 1;
    sb[22] = 12;
    sb[28] = 4;
    sb[40..48].copy_from_slice(&264u64.to_le_bytes());
    sb[64] = 164; // inode table
    sb[72] = 234; // directory
    sb[88..].fill(255);
    image.extend(sb);
    image.extend([
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4,
        0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 100, 248, 15, 0, 1, 5,
        1, 1, 39, 24, 227, 102, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ]);
    let mut inodes = [0u8; 68];
    inodes[0] = 1; // root
    inodes[24] = 31;
    inodes[32] = 2; // regular file
    inodes[48] = 96;
    inodes[52..56].fill(255);
    inodes[60] = 68;
    inodes[64..].copy_from_slice(&[68, 0, 0, 1]);
    image.extend([68, 128]);
    image.extend(inodes);
    image.extend([28, 128]);
    image.extend([0; 12]);
    image.extend([32, 0, 0, 0, 2, 0, 7, 0]);
    image.extend(b".DirIcon");
    image
}

// Like `with_icon`, but `.DirIcon` is a symlink to `icon.png`, as in real AppImages.
fn with_symlinked_icon() -> Vec<u8> {
    let mut image = with_icon();
    image.truncate(64 + 96 + 68); // header, superblock, PNG
    image[64 + 4] = 3; // inodes
    image[64 + 40..64 + 48].copy_from_slice(&312u64.to_le_bytes());
    image[64 + 72..64 + 80].copy_from_slice(&266u64.to_le_bytes()); // directory
    let mut inodes = [0u8; 100];
    inodes[0] = 1; // root, offset 0
    inodes[24] = 47;
    inodes[32] = 2; // icon.png, offset 32
    inodes[48] = 96;
    inodes[52..56].fill(255);
    inodes[60] = 68;
    inodes[64..68].copy_from_slice(&[68, 0, 0, 1]);
    inodes[68] = 3; // .DirIcon symlink, offset 68
    inodes[88] = 8;
    inodes[92..].copy_from_slice(b"icon.png");
    image.extend([100, 128]);
    image.extend(inodes);
    image.extend([44, 128]);
    image.extend([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    image.extend([68, 0, 0, 0, 3, 0, 7, 0]);
    image.extend(b".DirIcon");
    image.extend([32, 0, 0, 0, 2, 0, 7, 0]);
    image.extend(b"icon.png");
    image
}

/// squashfs_reader 0.1.1 panicked on any symlink in a directory (vendored fix).
#[test]
fn symlinked_dir_icon_is_found() {
    let fx = Fx::new();
    let src = fx.image("dl/Linked.AppImage");
    let image = with_symlinked_icon();
    fs::write(&src, &image).unwrap();
    assert_eq!(preview(&src).as_deref(), Some(&image[160..228]));
    let imported = import(&fx.dirs(), &fx.ai_dir(), &src, &opts(Placement::InPlace)).unwrap();
    let entry = fs::read_to_string(&imported.entries[0]).unwrap();
    assert!(entry.contains("aliadesk-icons/"), "{entry}");
}

#[test]
fn embedded_icon_is_shared_and_manual_icon_wins() {
    let fx = Fx::new();
    let src = fx.image("dl/Test.AppImage");
    let image = with_icon();
    fs::write(&src, &image).unwrap();
    let mut options = opts(Placement::InPlace);
    let imported = import(&fx.dirs(), &fx.ai_dir(), &src, &options).unwrap();
    let icon = |p: &Path| {
        fs::read_to_string(p)
            .unwrap()
            .lines()
            .find_map(|s| s.strip_prefix("Icon="))
            .unwrap()
            .to_owned()
    };
    let saved = icon(&imported.entries[0]);
    assert_eq!(saved, icon(&imported.entries[1]));
    assert_eq!(fs::read(&saved).unwrap(), &image[160..228]);
    // the name must not change with the Rust version: launchers store the full path
    assert!(
        saved.ends_with("aliadesk-icons/888b3ac6abdf639a.png"),
        "{saved}"
    );
    let manual = fx.p("dl/chosen.png");
    fs::copy(&saved, &manual).unwrap();
    options.icon = Some(manual.display().to_string());
    let second = import(&fx.dirs(), &fx.ai_dir(), &src, &options).unwrap();
    assert_eq!(icon(&second.entries[0]), manual.display().to_string());

    // the saved icon goes with the last launcher that uses it; a manual icon is never touched
    remove(&fx.dirs(), &fx.ai_dir(), &src, RemoveScope::MenuOnly).unwrap();
    assert!(Path::new(&saved).exists(), "desktop entry still uses it");
    let third = import(&fx.dirs(), &fx.ai_dir(), &src, &opts(Placement::InPlace)).unwrap();
    assert_eq!(icon(&third.entries[0]), saved, "same bytes, same file");
    remove(&fx.dirs(), &fx.ai_dir(), &src, RemoveScope::Everything).unwrap();
    assert!(!Path::new(&saved).exists());
    assert!(manual.exists());
}

/// The list asks for previews after every click; a changed file must not keep its old one.
#[test]
fn preview_follows_a_replaced_file() {
    let fx = Fx::new();
    let src = fx.image("dl/Old.AppImage");
    let image = with_icon();
    fs::write(&src, &image).unwrap();
    assert_eq!(preview(&src).as_deref(), Some(&image[160..228]));
    assert_eq!(preview(&src).as_deref(), Some(&image[160..228]));
    fs::write(&src, fake(2)).unwrap();
    assert_eq!(preview(&src), None);
    // unchanged file (same inode, size and mtime): the cached result is used, not re-read
    fs::write(&src, &image).unwrap();
    assert!(preview(&src).is_some());
    let when = fs::metadata(&src).unwrap().modified().unwrap();
    let mut broken = image.clone();
    broken[205] ^= 1;
    fs::write(&src, &broken).unwrap();
    fs::File::options()
        .write(true)
        .open(&src)
        .unwrap()
        .set_modified(when)
        .unwrap();
    assert_eq!(
        preview(&src).as_deref(),
        Some(&image[160..228]),
        "cache hit"
    );
}

#[test]
fn broken_embedded_image_keeps_default_icon() {
    let fx = Fx::new();
    let src = fx.image("dl/Test.AppImage");
    let mut image = with_icon();
    image[205] ^= 1; // corrupt the pixel data, leave the header intact
    fs::write(&src, image).unwrap();
    let imported = import(&fx.dirs(), &fx.ai_dir(), &src, &opts(Placement::Copy)).unwrap();
    assert!(
        fs::read_to_string(&imported.entries[0])
            .unwrap()
            .contains("Icon=application-x-executable\n")
    );
    assert!(!fx.dirs().data_home.join("aliadesk-icons").exists());
}
