// SPDX-License-Identifier: GPL-3.0-or-later
use aliadesk::core::appimage::*;
use aliadesk::core::appimage_icon::preview;
use aliadesk::core::entry::{Kind, NewEntry};
use aliadesk::core::error::CoreError;
use aliadesk::core::fsops::Overwrite;
use aliadesk::core::integration::{Location, Managed, create, list_managed, load};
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
            config_home: self.p("home/cfg"),
            data_dirs: vec![],
            extra_app_dirs: vec![],
            desktop: Some(self.p("home/Desktop")),
            desktops: vec![],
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

/// The same rule as for a replaced file: what still uses the AppImage must not break.
#[test]
fn remove_everything_keeps_a_file_that_is_still_used() {
    for case in ["autostart", "own launcher of another kind", "command"] {
        let f = Fx::new();
        let src = f.image("dl/App.AppImage");
        let app = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)).unwrap();
        let user = match case {
            "autostart" => {
                let p = f.p("home/cfg/autostart/x.desktop");
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(
                    &p,
                    format!("[Desktop Entry]\nExec={}\n", app.appimage.display()),
                )
                .unwrap();
                p
            }
            "command" => {
                let p = f.p("home/.local/bin/app");
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                symlink(&app.appimage, &p).unwrap();
                p
            }
            _ => {
                let mut e = load(&list_managed(&f.dirs())[0]).unwrap();
                e.name = "In terminal".into();
                e.kind = Kind::Executable(app.appimage.clone());
                create(&f.dirs(), &e, false, true).unwrap().remove(0)
            }
        };
        let out = remove(
            &f.dirs(),
            &f.ai_dir(),
            &app.appimage,
            RemoveScope::Everything,
        )
        .unwrap();
        assert_eq!(out.entries.len(), 2, "{case}");
        assert_eq!(out.deleted_file, None, "{case}");
        assert_eq!(out.kept_file, Some(app.appimage.clone()), "{case}");
        assert_eq!(out.used_by, Some(user), "{case}");
        assert!(app.appimage.exists(), "{case}");
    }
}

/// A longer name, or a file of the same name elsewhere, is another app.
#[test]
fn remove_everything_is_not_fooled_by_similar_names() {
    for case in [
        "own, longer name",
        "own, other folder",
        "foreign, longer name",
    ] {
        let f = Fx::new();
        let src = f.image("dl/Studio.AppImage");
        let app = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)).unwrap();
        let mut o = opts(Placement::InPlace);
        o.name = "Other".into();
        match case {
            "own, longer name" => {
                let other = f.image("dl/LM-Studio.AppImage");
                import(&f.dirs(), &f.ai_dir(), &other, &o).unwrap();
            }
            "own, other folder" => {
                let other = f.image("else/Studio.AppImage");
                import(&f.dirs(), &f.ai_dir(), &other, &o).unwrap();
            }
            _ => {
                let p = f.p("home/.local/share/applications/x.desktop");
                fs::write(&p, "[Desktop Entry]\nExec=/opt/LM-Studio.AppImage\n").unwrap();
            }
        }
        let out = remove(
            &f.dirs(),
            &f.ai_dir(),
            &app.appimage,
            RemoveScope::Everything,
        )
        .unwrap();
        assert_eq!((out.kept_file, out.used_by), (None, None), "{case}");
        assert!(!app.appimage.exists(), "{case}");
    }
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
        let CoreError::Kept { path, .. } = e else {
            panic!("{pl:?}: {e:?}");
        };
        assert_eq!(path, fs::canonicalize(&target).unwrap(), "{pl:?}");
        assert_eq!(fs::read(&target).unwrap(), fake(2), "{pl:?}");
    }
}

/// A launcher of the file from an earlier import, under its own name.
fn older_launcher(f: &Fx, kind: Kind, desktop: bool) -> PathBuf {
    let e = NewEntry {
        kind,
        name: "Older".into(),
        comment: None,
        icon: None,
        categories: vec![],
        terminal: false,
        workdir: None,
    };
    create(&f.dirs(), &e, desktop, !desktop).unwrap().remove(0)
}

fn exec_target_of(f: &Fx, launcher: &Path) -> PathBuf {
    let all = list_managed(&f.dirs());
    let m = all.into_iter().find(|m| m.path == launcher).unwrap();
    m.exec_target.unwrap()
}

#[test]
fn import_move_takes_existing_launchers_along() {
    for pl in [Placement::Move, Placement::Copy] {
        let f = Fx::new();
        let src = f.image("dl/App.AppImage");
        let other = f.image("dl/Other.AppImage");
        let app = older_launcher(&f, Kind::AppImage(src.clone()), true);
        let open = older_launcher(&f, Kind::Open(src.clone()), false);
        let foreign = older_launcher(&f, Kind::AppImage(other.clone()), false);
        let own_line = format!("TryExec={}\n", src.display());
        fs::write(&app, fs::read_to_string(&app).unwrap() + &own_line).unwrap();

        let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(pl)).unwrap();
        // a copy leaves the file where it was, and so its launchers
        let want = if pl == Placement::Move {
            &r.appimage
        } else {
            &src
        };
        assert_eq!(&exec_target_of(&f, &app), want, "{pl:?}");
        assert_eq!(&exec_target_of(&f, &open), want, "{pl:?}");
        assert_eq!(exec_target_of(&f, &foreign), other, "{pl:?}");
        let text = fs::read_to_string(&app).unwrap();
        assert!(
            text.contains(&format!("TryExec={}\n", want.display())),
            "{text}"
        );
        assert!(fs::read_to_string(&open).unwrap().contains("xdg-open"));
    }
}

/// A launcher that cannot be written anew stops the import while nothing has changed yet.
#[test]
fn import_checks_existing_launchers_before_moving_the_file() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    let old = older_launcher(&f, Kind::AppImage(src.clone()), true);
    let text = fs::read_to_string(&old).unwrap() + "Categories=Unknown;\n";
    fs::write(&old, text).unwrap();
    let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move));
    assert!(
        matches!(&r, Err(CoreError::Launcher { path, .. }) if *path == old),
        "{r:?}"
    );
    assert!(src.exists());
    assert_eq!(list_managed(&f.dirs()).len(), 1);
}

/// A start line changed by hand cannot follow, so the file must not move away from it.
#[test]
fn a_file_stays_while_a_changed_start_line_names_it() {
    // in the last case the file is chosen through a linked folder
    for (line, folder) in [
        ("\"{}\" --no-sandbox", "dl"),
        ("\"{}\" %U", "dl"),
        ("env A=1 {}", "dl"),
        ("\"{}\" -n", "linked"),
    ] {
        let f = Fx::new();
        let src = f.image("dl/My App.AppImage");
        symlink(f.p("dl"), f.p("linked")).unwrap();
        let old = older_launcher(&f, Kind::AppImage(src.clone()), true);
        let line = line.replace("{}", src.to_str().unwrap());
        let chosen = f.p(folder).join("My App.AppImage");
        let set = |line: &str| {
            let text = fs::read_to_string(&old).unwrap();
            let text = text.lines().map(|l| match l.starts_with("Exec=") {
                true => format!("Exec={line}\n"),
                false => format!("{l}\n"),
            });
            fs::write(&old, text.collect::<String>()).unwrap();
        };
        set(&line);
        let r = import(&f.dirs(), &f.ai_dir(), &chosen, &opts(Placement::Move));
        assert!(
            matches!(&r, Err(CoreError::Launcher { path, .. }) if *path == old),
            "{line}: {r:?}"
        );
        assert!(src.exists(), "{line}");
        assert_eq!(list_managed(&f.dirs()).len(), 1, "{line}");

        // nothing is left behind by a copy, and another file is no reason to stop
        import(&f.dirs(), &f.ai_dir(), &chosen, &opts(Placement::Copy)).unwrap();
        fs::remove_file(f.ai_dir().join("My App.AppImage")).unwrap();
        set("\"/opt/Other.AppImage\" -n");
        import(&f.dirs(), &f.ai_dir(), &chosen, &opts(Placement::Move)).unwrap();
        assert!(!src.exists(), "{line}");
    }
}

/// No launcher may point to where the file is not, whether it went back or had to stay.
#[test]
fn launchers_match_the_file_after_a_failed_import() {
    for replaced in [false, true] {
        let f = Fx::new();
        let src = f.image("dl/App.AppImage");
        let old = older_launcher(&f, Kind::AppImage(src.clone()), true);
        let mut o = opts(Placement::Move);
        o.desktop = false;
        if replaced {
            f.image("home/Applications/App.AppImage");
            o.overwrite_appimage = Overwrite::Confirmed;
        }
        fs::remove_dir_all(f.p("home/.local/share/applications")).unwrap();
        fs::write(f.p("home/.local/share/applications"), "x").unwrap();
        import(&f.dirs(), &f.ai_dir(), &src, &o).unwrap_err();
        assert_eq!(src.exists(), !replaced);
        let target = exec_target_of(&f, &old);
        assert_eq!(target == src, !replaced);
        assert!(target.exists(), "{}", target.display());
    }
}

/// The new entries are written, one old launcher is not: the file stays with the new ones.
#[test]
fn import_says_where_the_file_is_if_a_launcher_cannot_follow() {
    let f = Fx::new();
    let src = f.image("dl/App.AppImage");
    older_launcher(&f, Kind::AppImage(src.clone()), false);
    let writable = older_launcher(&f, Kind::AppImage(src.clone()), true);
    let menu = f.p("home/.local/share/applications");
    fs::set_permissions(&menu, fs::Permissions::from_mode(0o555)).unwrap();
    // root ignores the read-only folder, so the failure cannot be provoked
    let root = fs::write(menu.join("probe"), "x").is_ok();
    let mut o = opts(Placement::Move);
    o.menu = false;
    let r = (!root).then(|| import(&f.dirs(), &f.ai_dir(), &src, &o));
    fs::set_permissions(&menu, fs::Permissions::from_mode(0o755)).unwrap();
    let Some(r) = r else {
        eprintln!("skipped: running as root");
        return;
    };
    let Err(CoreError::Kept { path, .. }) = r else {
        panic!("{r:?}");
    };
    assert_eq!(fs::read(&path).unwrap(), fake(2));
    assert!(
        list_managed(&f.dirs())
            .iter()
            .any(|m| m.name == "My App" && m.exec_target.as_deref() == Some(path.as_path()))
    );
    // its turn comes after the one that failed
    assert_eq!(exec_target_of(&f, &writable), path);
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

// Like `with_icon`, with another pixel (data, checksum) in the PNG.
fn with_other_icon() -> Vec<u8> {
    let mut image = with_icon();
    image[201..216].copy_from_slice(&[120, 218, 99, 96, 252, 15, 0, 1, 4, 1, 1, 86, 223, 163, 184]);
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

/// `Applications/App-1.2.AppImage` with menu and desktop entry, the new file in `dl/`.
struct Upd {
    f: Fx,
    old: PathBuf,
    new: PathBuf,
}

impl Upd {
    fn new() -> Self {
        Self::named("App-1.2.AppImage", "dl/App-1.3.AppImage")
    }
    fn named(old: &str, new: &str) -> Self {
        let f = Fx::new();
        let src = f.image(&format!("dl/old/{old}"));
        let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)).unwrap();
        let new = f.image(new);
        fs::write(&new, newer()).unwrap();
        Self {
            old: r.appimage,
            new,
            f,
        }
    }
    fn with_icons(old: &[u8], new: &[u8]) -> Self {
        let f = Fx::new();
        let src = f.image("dl/old/App-1.2.AppImage");
        fs::write(&src, old).unwrap();
        let r = import(&f.dirs(), &f.ai_dir(), &src, &opts(Placement::Move)).unwrap();
        let path = f.image("dl/App-1.3.AppImage");
        fs::write(&path, new).unwrap();
        Self {
            old: r.appimage,
            new: path,
            f,
        }
    }
    fn row(&self) -> Vec<Managed> {
        list_managed(&self.f.dirs())
            .into_iter()
            .filter(|m| m.name == "My App")
            .collect()
    }
    fn run(&self, new: &Path, pl: Placement, old_file: OldFile) -> Result<Replaced, CoreError> {
        self.run_with(new, pl, old_file, Overwrite::Never)
    }
    fn run_with(
        &self,
        new: &Path,
        placement: Placement,
        old_file: OldFile,
        overwrite_appimage: Overwrite,
    ) -> Result<Replaced, CoreError> {
        let row = self.row();
        let entry = load(&row[0]).unwrap();
        replace(
            &self.f.dirs(),
            &self.f.ai_dir(),
            &self.old,
            new,
            &row,
            &entry,
            &ReplaceOptions {
                placement,
                make_executable: true,
                overwrite_appimage,
                old_file,
            },
        )
    }
    fn targets(&self) -> Vec<PathBuf> {
        list_managed(&self.f.dirs())
            .into_iter()
            .filter(|m| m.source.is_none())
            .map(|m| m.exec_target.unwrap())
            .collect()
    }
}

fn newer() -> Vec<u8> {
    let mut v = fake(2);
    v.extend(b"newer");
    v
}

#[test]
fn replace_moves_new_file_and_switches_menu_and_desktop() {
    let u = Upd::new();
    let before = load(&u.row()[0]).unwrap();
    let r = u.run(&u.new, Placement::Move, OldFile::Keep).unwrap();
    let target = u.f.ai_dir().join("App-1.3.AppImage");
    assert_eq!(r.appimage, target);
    assert_eq!((r.deleted_file, r.kept), (None, None));
    assert_eq!(u.targets(), [target.clone(), target.clone()]);
    assert_eq!(fs::read(&target).unwrap(), newer());
    assert_eq!(mode(&target) & 0o111, 0o111);
    assert!(u.old.exists() && !u.new.exists());
    let after = load(&u.row()[0]).unwrap();
    assert_eq!(
        (after.name, after.categories),
        (before.name, before.categories)
    );
}

#[test]
fn replace_deletes_old_only_when_asked() {
    let u = Upd::new();
    let r = u.run(&u.new, Placement::Copy, OldFile::Delete).unwrap();
    assert_eq!((r.deleted_file, r.kept), (Some(u.old.clone()), None));
    assert!(!u.old.exists() && u.new.exists());
}

#[test]
fn replace_switches_every_own_launcher_of_the_file() {
    let u = Upd::new();
    for (name, kind) in [
        ("Second", Kind::AppImage(u.old.clone())),
        ("As program", Kind::Executable(u.old.clone())),
        ("As file", Kind::Open(u.old.clone())),
    ] {
        let mut e = load(&u.row()[0]).unwrap();
        (e.name, e.kind) = (name.into(), kind);
        create(&u.f.dirs(), &e, true, false).unwrap();
    }
    let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
    assert_eq!(u.targets(), vec![r.appimage.clone(); 5]);
    assert!(!u.old.exists());
    let all = list_managed(&u.f.dirs());
    for (name, kind) in [
        ("Second", Kind::AppImage(r.appimage.clone())),
        ("As program", Kind::Executable(r.appimage.clone())),
        ("As file", Kind::Open(r.appimage.clone())),
    ] {
        let m = all.iter().find(|m| m.name == name).unwrap();
        assert_eq!(load(m).unwrap().kind, kind);
    }
}

#[test]
fn replace_keeps_old_file_while_a_foreign_launcher_uses_it() {
    let u = Upd::new();
    let x = u.f.p("home/.local/share/applications/x.desktop");
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=X\nExec=\"{}\" --no-sandbox\n",
        u.old.display()
    );
    fs::write(&x, &text).unwrap();
    let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
    assert_eq!(
        (r.deleted_file, r.kept),
        (None, Some(Kept::UsedBy(x.clone())))
    );
    assert!(u.old.exists());
    assert_eq!(fs::read_to_string(&x).unwrap(), text);
}

/// Rewriting such a copy would drop the note about its source.
#[test]
fn replace_never_rewrites_a_desktop_copy_of_another_app() {
    let u = Upd::new();
    let copy = u.f.p("home/Desktop/other.desktop");
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Other\nName[de]=Andere\nExec={}\n\
         X-AliaDesk-Managed=true\nX-AliaDesk-Source=other.desktop\n",
        u.old.display()
    );
    fs::write(&copy, &text).unwrap();
    let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
    assert_eq!(r.kept, Some(Kept::UsedBy(copy.clone())));
    assert!(u.old.exists());
    assert_eq!(fs::read_to_string(&copy).unwrap(), text);
}

#[test]
fn replace_same_name_in_another_folder_can_delete_the_old_file() {
    let u = Upd::named("nvim.appimage", "home/tools/nvim.appimage");
    let r = u.run(&u.new, Placement::InPlace, OldFile::Delete).unwrap();
    assert_eq!(r.kept, None);
    assert_eq!(u.targets(), [u.new.clone(), u.new.clone()]);
    assert!(!u.old.exists() && u.new.exists());
}

#[test]
fn replace_keeps_old_file_outside_the_folder() {
    let f = Fx::new();
    let old = f.image("dl/App-1.2.AppImage");
    import(&f.dirs(), &f.ai_dir(), &old, &opts(Placement::InPlace)).unwrap();
    let new = f.image("dl/App-1.3.AppImage");
    let u = Upd { f, old, new };
    let r = u.run(&u.new, Placement::InPlace, OldFile::Delete).unwrap();
    assert_eq!((r.deleted_file, r.kept), (None, Some(Kept::ByRule)));
    assert!(u.old.exists());
}

#[test]
fn replace_refuses_the_same_file() {
    let u = Upd::new();
    let link = u.f.p("dl/Link-1.3.AppImage");
    fs::hard_link(&u.old, &link).unwrap();
    for new in [&u.old, &link] {
        let e = u.run(new, Placement::Move, OldFile::Delete).unwrap_err();
        assert!(matches!(e, CoreError::SameFile), "{e}");
    }
    assert!(u.old.exists() && link.exists());
    assert_eq!(u.targets(), [u.old.clone(), u.old.clone()]);
}

#[test]
fn replace_failure_deletes_nothing_and_can_be_repeated() {
    let u = Upd::new();
    let menu = u.f.p("home/.local/share/applications");
    fs::set_permissions(&menu, fs::Permissions::from_mode(0o555)).unwrap();
    let e = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap_err();
    fs::set_permissions(&menu, fs::Permissions::from_mode(0o755)).unwrap();
    let CoreError::Unfinished { kept, .. } = e else {
        panic!("{e}");
    };
    assert_eq!(kept, u.f.ai_dir().join("App-1.3.AppImage"));
    assert!(kept.exists() && u.old.exists());
    let r = u.run(&kept, Placement::InPlace, OldFile::Delete).unwrap();
    assert_eq!(u.targets(), [kept.clone(), kept]);
    assert_eq!(r.deleted_file, Some(u.old.clone()));
}

#[test]
fn replace_same_name_needs_confirmation() {
    let u = Upd::named("App.AppImage", "dl/App.AppImage");
    let e = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap_err();
    assert!(matches!(e, CoreError::Exists(p) if p == u.old));
    assert_eq!(fs::read(&u.old).unwrap(), fake(2));
    let r = u
        .run_with(
            &u.new,
            Placement::Move,
            OldFile::Delete,
            Overwrite::Confirmed,
        )
        .unwrap();
    assert_eq!((r.deleted_file, r.kept), (None, None));
    assert_eq!(fs::read(&u.old).unwrap(), newer(), "the new file stays");
}

#[test]
fn replace_repairs_a_missing_old_file() {
    let u = Upd::new();
    fs::remove_file(&u.old).unwrap();
    let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
    assert_eq!((r.deleted_file, r.kept), (None, None));
    assert_eq!(u.targets(), [r.appimage.clone(), r.appimage]);
}

#[test]
fn replace_rejects_text_before_touching_anything() {
    let u = Upd::new();
    fs::write(&u.new, "just text, long enough for a header").unwrap();
    let e = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap_err();
    assert!(matches!(e, CoreError::NotAppImage), "{e}");
    assert!(u.new.exists() && u.old.exists());
    assert_eq!(u.targets(), [u.old.clone(), u.old.clone()]);
}

#[test]
fn placing_keeps_a_file_that_is_already_at_home() {
    let u = Upd::new();
    let at = |new: &Path, old: &Path| {
        let p = placing(&u.f.ai_dir(), old, new);
        (p.fixed, p.default)
    };
    let tool = u.f.image("home/tools/App-1.2.AppImage");
    let beside = u.f.image("home/tools/App-1.3.AppImage");
    let inside = u.f.image("home/Applications/App-1.3.AppImage");
    assert_eq!(at(&u.new, &u.old), (false, Placement::Move));
    assert_eq!(at(&inside, &u.old), (true, Placement::InPlace));
    assert_eq!(at(&beside, &tool), (true, Placement::InPlace));
    assert_eq!(at(&u.new, &tool), (false, Placement::InPlace));
}

#[test]
fn remove_does_not_report_a_missing_file_as_kept() {
    let u = Upd::new();
    fs::remove_file(&u.old).unwrap();
    let r = remove(&u.f.dirs(), &u.f.ai_dir(), &u.old, RemoveScope::Everything).unwrap();
    assert_eq!((r.deleted_file, r.kept_file), (None, None));
    assert!(u.targets().is_empty());
}

/// The launcher names the old file through a linked folder and the file is gone: after the
/// move that path leads to the new file.
#[test]
fn replace_never_deletes_the_new_file_through_a_linked_folder() {
    let mut u = Upd::named("App.AppImage", "dl/App.AppImage");
    fs::remove_file(&u.old).unwrap();
    symlink(u.f.ai_dir(), u.f.p("home/linked")).unwrap();
    u.old = u.f.p("home/linked/App.AppImage");
    let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
    assert_eq!((r.deleted_file, r.kept), (None, None));
    assert_eq!(fs::read(&r.appimage).unwrap(), newer());
}

#[test]
fn replace_moving_the_new_file_takes_its_own_launchers_along() {
    let u = Upd::new();
    let mut e = load(&u.row()[0]).unwrap();
    (e.name, e.kind) = ("Newer".into(), Kind::AppImage(u.new.clone()));
    create(&u.f.dirs(), &e, true, true).unwrap();
    let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
    assert_eq!(u.targets(), vec![r.appimage; 4]);
}

/// Autostart entries, links to the file and the `\\s` spelling of a space count as use.
#[test]
fn replace_keeps_old_file_for_autostart_links_and_escaped_names() {
    let entry = |exec: &str| format!("[Desktop Entry]\nType=Application\nName=X\nExec={exec}\n");
    for case in ["autostart", "link in folder", "command", "escaped"] {
        let u = Upd::named("My App-1.2.AppImage", "dl/My App-1.3.AppImage");
        let user = match case {
            "autostart" => {
                let p = u.f.p("home/cfg/autostart/x.desktop");
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(&p, entry(&format!("\"{}\"", u.old.display()))).unwrap();
                p
            }
            "link in folder" => {
                let p = u.f.ai_dir().join("current.AppImage");
                symlink(&u.old, &p).unwrap();
                p
            }
            "command" => {
                let p = u.f.p("home/.local/bin/my-app");
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                symlink(&u.old, &p).unwrap();
                p
            }
            _ => {
                let p = u.f.p("home/.local/share/applications/x.desktop");
                let name = u.old.file_name().unwrap().to_str().unwrap();
                fs::write(&p, entry(&name.replace(' ', "\\s"))).unwrap();
                p
            }
        };
        let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
        assert_eq!(r.kept, Some(Kept::UsedBy(user)), "{case}");
        assert!(u.old.exists(), "{case}");
    }
}

/// The old file stays in its place, so a changed start line that names it stops nothing.
#[test]
fn replace_goes_on_if_a_changed_start_line_names_the_old_file() {
    let u = Upd::new();
    let mut e = load(&u.row()[0]).unwrap();
    e.name = "Second".into();
    let p = create(&u.f.dirs(), &e, true, false).unwrap().remove(0);
    let text = fs::read_to_string(&p).unwrap();
    fs::write(&p, text.replace("AppImage\"\n", "AppImage\" -n\n")).unwrap();
    let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
    assert_eq!((r.deleted_file, r.kept), (None, Some(Kept::UsedBy(p))));
    assert!(u.old.exists() && r.appimage.exists());
}

/// Everything is switched by then, so a file that cannot be deleted is no failure.
#[test]
fn replace_reports_an_undeletable_old_file_as_kept() {
    let mut u = Upd::new();
    let sub = u.f.ai_dir().join("sub");
    fs::create_dir(&sub).unwrap();
    fs::rename(&u.old, sub.join("App-1.2.AppImage")).unwrap();
    u.old = sub.join("App-1.2.AppImage");
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o555)).unwrap();
    let r = u.run(&u.new, Placement::Move, OldFile::Delete);
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
    let r = r.unwrap();
    assert_eq!((r.deleted_file, r.kept), (None, Some(Kept::ByRule)));
    assert_eq!(u.targets(), [r.appimage.clone(), r.appimage]);
}

#[test]
fn replace_checks_every_launcher_before_moving_the_file() {
    for case in [
        "edited one is gone",
        "another is invalid",
        "new file is named",
        "edited one was changed",
    ] {
        let u = Upd::new();
        let row = u.row();
        let entry = load(&row[0]).unwrap();
        if case == "edited one is gone" {
            fs::remove_file(&row[0].path).unwrap();
        } else if case == "edited one was changed" {
            let text = fs::read_to_string(&row[0].path).unwrap();
            let text = text.replace("AppImage\"\n", "AppImage\" -n\n");
            fs::write(&row[0].path, text).unwrap();
        } else if case == "new file is named" {
            let e = NewEntry {
                kind: Kind::AppImage(u.new.clone()),
                name: "Second".into(),
                ..entry.clone()
            };
            let p = create(&u.f.dirs(), &e, true, false).unwrap();
            let text = fs::read_to_string(&p[0]).unwrap();
            fs::write(&p[0], text.replace("AppImage\"\n", "AppImage\" -n\n")).unwrap();
        } else {
            let mut e = entry.clone();
            e.name = "Second".into();
            let p = create(&u.f.dirs(), &e, true, false).unwrap();
            let text = fs::read_to_string(&p[0]).unwrap();
            let bad: Vec<_> = text
                .lines()
                .filter(|l| !l.starts_with("Categories="))
                .chain(["Categories=Unknown;\n"])
                .collect();
            fs::write(&p[0], bad.join("\n")).unwrap();
        }
        let o = ReplaceOptions {
            placement: Placement::Move,
            make_executable: true,
            overwrite_appimage: Overwrite::Never,
            old_file: OldFile::Delete,
        };
        let r = replace(&u.f.dirs(), &u.f.ai_dir(), &u.old, &u.new, &row, &entry, &o);
        let Err(CoreError::Launcher { path, .. }) = &r else {
            panic!("{case}: {r:?}");
        };
        let edited = case.starts_with("edited");
        assert_eq!(*path == row[0].path, edited, "{case}: {r:?}");
        assert!(u.new.exists() && u.old.exists(), "{case}");
        assert!(!u.f.ai_dir().join("App-1.3.AppImage").exists());
    }
}

/// The desktop is read-only: other launchers go first, then the edited row, and a
/// repetition finishes the rest.
#[test]
fn replace_stopped_halfway_can_be_repeated() {
    for other in [false, true] {
        let u = Upd::new();
        if other {
            let mut e = load(&u.row()[0]).unwrap();
            e.name = "Second".into();
            create(&u.f.dirs(), &e, true, false).unwrap(); // desktop only
        }
        let desk = u.f.p("home/Desktop");
        fs::set_permissions(&desk, fs::Permissions::from_mode(0o555)).unwrap();
        let e = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap_err();
        fs::set_permissions(&desk, fs::Permissions::from_mode(0o755)).unwrap();
        let CoreError::Unfinished { kept, .. } = e else {
            panic!("{e}");
        };
        let row = u.row();
        let menu = row.iter().find(|m| m.location == Location::Menu).unwrap();
        let expected = if other { &u.old } else { &kept };
        assert_eq!(menu.exec_target.as_ref(), Some(expected), "row goes last");
        assert!(u.old.exists());
        let r = u.run(&kept, Placement::InPlace, OldFile::Delete).unwrap();
        assert_eq!(r.deleted_file, Some(u.old.clone()));
        assert!(u.targets().iter().all(|t| *t == kept));
    }
}

#[test]
fn replace_keeps_a_chosen_icon() {
    let u = Upd::with_icons(&with_icon(), &with_other_icon());
    let icon = u.f.p("home/my.png").display().to_string();
    fs::write(&icon, "x").unwrap();
    let mut e = load(&u.row()[0]).unwrap();
    (e.name, e.icon) = ("Second".into(), Some(icon.clone()));
    create(&u.f.dirs(), &e, true, false).unwrap();
    u.run(&u.new, Placement::Move, OldFile::Keep).unwrap();
    let all = list_managed(&u.f.dirs());
    let m = all.iter().find(|m| m.name == "Second").unwrap();
    assert_eq!(load(m).unwrap().icon, Some(icon));
}

#[test]
fn replace_keeps_the_kind_and_terminal_of_the_edited_launcher() {
    let u = Upd::new();
    let mut e = load(&u.row()[0]).unwrap();
    (e.name, e.kind) = ("In terminal".into(), Kind::Executable(u.old.clone()));
    e.terminal = true;
    create(&u.f.dirs(), &e, true, false).unwrap();
    let find = || {
        let all = list_managed(&u.f.dirs());
        all.into_iter().find(|m| m.name == "In terminal").unwrap()
    };
    let o = ReplaceOptions {
        placement: Placement::Move,
        make_executable: true,
        overwrite_appimage: Overwrite::Never,
        old_file: OldFile::Keep,
    };
    let entry = load(&find()).unwrap();
    let dir = u.f.ai_dir();
    let r = replace(&u.f.dirs(), &dir, &u.old, &u.new, &[find()], &entry, &o).unwrap();
    let after = load(&find()).unwrap();
    assert_eq!(after.kind, Kind::Executable(r.appimage));
    assert!(after.terminal);
}

fn icons(u: &Upd) -> Vec<String> {
    let all = list_managed(&u.f.dirs());
    all.iter().map(|m| m.icon.clone().unwrap()).collect()
}

/// An icon AliaDesk took from the old AppImage follows the new version, for every launcher.
#[test]
fn replace_takes_the_icon_of_the_new_version() {
    let u = Upd::with_icons(&with_icon(), &with_other_icon());
    let before = icons(&u);
    assert!(before.len() == 2 && before[0] == before[1]);
    u.run(&u.new, Placement::Move, OldFile::Keep).unwrap();
    let after = icons(&u);
    assert_eq!(after.len(), 2);
    for i in &after {
        assert_eq!(fs::read(i).unwrap(), with_other_icon()[160..228]);
    }
    assert!(!Path::new(&before[0]).exists(), "nothing uses it any more");
}

#[test]
fn replace_keeps_the_saved_icon_if_the_new_version_has_none() {
    let u = Upd::with_icons(&with_icon(), &newer());
    let before = icons(&u);
    u.run(&u.new, Placement::Move, OldFile::Keep).unwrap();
    assert_eq!(icons(&u), before);
    assert_eq!(fs::read(&before[0]).unwrap(), with_icon()[160..228]);
}

#[test]
fn replace_keeps_an_old_icon_another_launcher_still_uses() {
    let u = Upd::with_icons(&with_icon(), &with_other_icon());
    let old_icon = icons(&u).remove(0);
    let other = u.f.image("dl/Other.AppImage");
    fs::write(&other, with_icon()).unwrap();
    let mut o = opts(Placement::Move);
    o.name = "Other".into();
    import(&u.f.dirs(), &u.f.ai_dir(), &other, &o).unwrap();
    u.run(&u.new, Placement::Move, OldFile::Keep).unwrap();
    assert!(Path::new(&old_icon).exists());
}

/// "Reset" in the form of an AppImage: back to its own icon, as after an import.
#[test]
fn update_without_an_icon_takes_the_embedded_one() {
    let u = Upd::with_icons(&with_icon(), &newer());
    let embedded = icons(&u);
    let chosen = u.f.p("home/my.png").display().to_string();
    fs::write(&chosen, "x").unwrap();
    let save = |icon: Option<String>| {
        let mut e = load(&u.row()[0]).unwrap();
        e.icon = icon;
        update(&u.f.dirs(), &u.row(), e).unwrap();
        icons(&u)
    };
    assert_eq!(save(Some(chosen.clone())), [chosen.clone(), chosen.clone()]);
    assert!(
        !Path::new(&embedded[0]).exists(),
        "nothing uses it any more"
    );
    assert_eq!(save(None), embedded);
    assert_eq!(fs::read(&embedded[0]).unwrap(), with_icon()[160..228]);
    // the file is gone: saving still works
    fs::remove_file(&u.old).unwrap();
    save(None);
    assert_eq!(load(&u.row()[0]).unwrap().icon, None);
}

/// Without a "delete" button the question has to say why.
#[test]
fn probe_tells_when_an_existing_old_file_will_stay() {
    let f = Fx::new();
    let outside = f.image("dl/App-1.2.AppImage");
    let inside = f.image("home/Applications/App-1.2.AppImage");
    let new = f.image("dl/App-1.3.AppImage");
    let at = |old: &Path| {
        let p = probe_replace(&f.dirs(), &f.ai_dir(), old, &new);
        (p.old_deletable, p.old_stays)
    };
    assert_eq!(at(&outside), (false, true));
    assert_eq!(at(&inside), (true, false));
    assert_eq!(at(&f.p("dl/gone.AppImage")), (false, false));
}

#[test]
fn replace_leads_own_lines_to_the_new_file() {
    for new in ["dl/App-1.3.AppImage", "dl/App-1.3 (1).AppImage"] {
        let u = Upd::named("App-1.2.AppImage", new);
        let old = u.old.display();
        let extra = format!("TryExec={old}\n[Desktop Action n]\nName=N\nExec=\"{old}\" -n\n");
        for m in u.row() {
            fs::write(&m.path, fs::read_to_string(&m.path).unwrap() + &extra).unwrap();
        }
        let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
        assert_eq!((r.deleted_file, r.kept), (Some(u.old.clone()), None));
        for m in u.row() {
            let text = fs::read_to_string(&m.path).unwrap();
            assert_eq!(
                text.matches(r.appimage.to_str().unwrap()).count(),
                3,
                "{text}"
            );
        }
    }
}

/// Unquoted in a command, the new path with its space cannot be put in, so the line still
/// needs the old file.
#[test]
fn replace_keeps_old_file_while_an_own_line_names_it() {
    let u = Upd::named("App-1.2.AppImage", "dl/neu er/App-1.3.AppImage");
    let p = u.row()[0].path.clone();
    let line = format!("[Desktop Action n]\nName=N\nExec={} -n\n", u.old.display());
    fs::write(&p, fs::read_to_string(&p).unwrap() + &line).unwrap();
    let r = u.run(&u.new, Placement::InPlace, OldFile::Delete).unwrap();
    assert_eq!(
        (r.deleted_file, r.kept),
        (None, Some(Kept::UsedBy(p.clone())))
    );
    assert!(u.old.exists());
    assert!(fs::read_to_string(&p).unwrap().contains(&line));
}

/// The import stores the resolved path, by hand people write the one they know.
#[test]
fn replace_keeps_old_file_an_own_line_names_in_another_way() {
    for line in [
        "TryExec=SHORT/Applications/App-1.2.AppImage\n",
        "[Desktop Action n]\nName=N\nExec=sh -c \"\\\\$HOME/Applications/App-1.2.AppImage -n\"\n",
    ] {
        let u = Upd::new();
        let short = u.f.p("short");
        symlink(u.f.p("home"), &short).unwrap();
        let line = line.replace("SHORT", short.to_str().unwrap());
        let p = u.row()[0].path.clone();
        fs::write(&p, fs::read_to_string(&p).unwrap() + &line).unwrap();
        let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
        assert_eq!((r.deleted_file, r.kept), (None, Some(Kept::UsedBy(p))));
        assert!(u.old.exists());
    }
}

/// A comment starts nothing.
#[test]
fn replace_deletes_the_old_file_named_only_in_a_comment() {
    let u = Upd::new();
    let p = u.row()[0].path.clone();
    let line = format!("# war {}\n", u.old.display());
    fs::write(&p, fs::read_to_string(&p).unwrap() + &line).unwrap();
    let r = u.run(&u.new, Placement::Move, OldFile::Delete).unwrap();
    assert_eq!((r.deleted_file, r.kept), (Some(u.old.clone()), None));
    assert!(fs::read_to_string(&p).unwrap().contains(&line));
}
