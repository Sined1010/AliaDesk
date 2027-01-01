// SPDX-License-Identifier: GPL-3.0-or-later
use aliadesk::core::entry::{AppEntry, Format, Kind, NewEntry};
use aliadesk::core::error::CoreError;
use aliadesk::core::integration::*;
use aliadesk::core::paths::XdgDirs;
use std::fs;
use std::os::unix::fs::PermissionsExt;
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
        f
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.tmp.path().join(rel)
    }
    fn dirs(&self) -> XdgDirs {
        XdgDirs {
            home: self.p("home"),
            data_home: self.p("home/.local/share"),
            config_home: self.p("home/.config"),
            data_dirs: vec![],
            extra_app_dirs: vec![],
            desktop: Some(self.p("home/Desktop")),
            desktops: vec![],
        }
    }
    fn app(&self, id: &str) -> AppEntry {
        let path = self.p(&format!("sys/{id}"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "[Desktop Entry]\nType=Application\nName=Fox\nExec=fox\n",
        )
        .unwrap();
        AppEntry {
            id: id.into(),
            name: "Fox".into(),
            comment: None,
            icon: None,
            format: Format::System,
            hidden: false,
            path,
        }
    }
}

fn mode(p: &Path) -> u32 {
    fs::metadata(p).unwrap().permissions().mode() & 0o7777
}

fn entry(kind: Kind) -> NewEntry {
    NewEntry {
        kind,
        name: "X".into(),
        comment: None,
        icon: None,
        categories: vec![],
        terminal: false,
        workdir: None,
    }
}

#[test]
fn link_unlink_roundtrip() {
    let fx = Fx::new();
    let app = fx.app("org.mozilla.firefox.desktop");
    let p = link_app(&fx.dirs(), &app).unwrap();
    assert_eq!(p, fx.p("home/Desktop/org.mozilla.firefox.desktop"));
    assert_eq!(mode(&p), 0o755);
    let l = list_managed(&fx.dirs());
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].source.as_deref(), Some("org.mozilla.firefox.desktop"));
    assert_eq!(l[0].location, Location::Desktop);
    unlink_app(&fx.dirs(), "org.mozilla.firefox.desktop").unwrap();
    assert!(!p.exists());
    unlink_app(&fx.dirs(), "org.mozilla.firefox.desktop").unwrap();
}

#[test]
fn link_refuses_foreign_same_name() {
    let fx = Fx::new();
    let app = fx.app("firefox.desktop");
    let t = fx.p("home/Desktop/firefox.desktop");
    fs::write(&t, "foreign").unwrap();
    let r = link_app(&fx.dirs(), &app);
    assert!(matches!(r, Err(CoreError::Exists(_))));
    assert_eq!(fs::read_to_string(&t).unwrap(), "foreign");
}

#[test]
fn desktop_status_tolerates_stale_probe() {
    let fx = Fx::new();
    let stale = fx.p(&format!(
        "home/Desktop/.aliadesk-probe-{}",
        std::process::id()
    ));
    fs::write(&stale, "").unwrap();
    assert!(matches!(
        desktop_status(&fx.dirs()),
        DesktopStatus::Ready(_)
    ));
    assert!(!stale.exists());
}

/// An app update can change how the app starts; the copy on the desktop does not know that.
#[test]
fn an_outdated_desktop_copy_is_found_and_renewed() {
    let f = Fx::new();
    let app = f.app("foo.desktop");
    let write = |exec: &str, extra: &str| {
        let text = format!("[Desktop Entry]\nType=Application\nName=Foo\nExec={exec}\n{extra}");
        fs::write(&app.path, text).unwrap();
    };
    write("/opt/foo-1/foo %U", "Name[de]=Fuh\n");
    link_app(&f.dirs(), &app).unwrap();
    let copy = || list_managed(&f.dirs()).remove(0);
    assert!(!outdated(&app, &copy()), "just made");
    write("/opt/foo-1/foo %U", "Name[de]=Neu\nIcon=new\n");
    assert!(!outdated(&app, &copy()), "starts the same way");
    write("/opt/foo-1/foo %U", "Path=/opt\n");
    assert!(outdated(&app, &copy()), "other working folder");
    write("/opt/foo-2/foo %U", "");
    assert!(outdated(&app, &copy()));

    refresh_copy(&app, &copy()).unwrap();
    assert!(!outdated(&app, &copy()));
    let text = fs::read_to_string(copy().path).unwrap();
    assert!(text.contains("Exec=/opt/foo-2/foo %U"), "{text}");
    assert_eq!(copy().source.as_deref(), Some("foo.desktop"));
    assert_eq!(mode(&copy().path), 0o755);

    // no longer ours: never overwritten
    let old = copy();
    fs::write(&old.path, "[Desktop Entry]\nName=Mine\n").unwrap();
    assert!(refresh_copy(&app, &old).is_err());
    assert!(fs::read_to_string(&old.path).unwrap().contains("Mine"));
}

#[test]
fn unlink_never_touches_foreign() {
    let fx = Fx::new();
    let t = fx.p("home/Desktop/firefox.desktop");
    fs::write(&t, "[Desktop Entry]\nName=F\n").unwrap();
    unlink_app(&fx.dirs(), "firefox.desktop").unwrap();
    assert!(t.exists());
    assert!(list_managed(&fx.dirs()).is_empty());
}

#[test]
fn desktop_status_missing_and_home() {
    let fx = Fx::new();
    let mut d = fx.dirs();
    d.desktop = None;
    assert_eq!(desktop_status(&d), DesktopStatus::Missing(None));
    d.desktop = Some(d.home.clone());
    assert_eq!(desktop_status(&d), DesktopStatus::Missing(None));
    d.desktop = Some(fx.p("home/Nope"));
    assert_eq!(
        desktop_status(&d),
        DesktopStatus::Missing(Some(fx.p("home/Nope")))
    );
    assert!(matches!(
        link_app(&d, &fx.app("a.desktop")),
        Err(CoreError::DesktopUnavailable)
    ));
    assert_eq!(
        desktop_status(&fx.dirs()),
        DesktopStatus::Ready(fx.p("home/Desktop"))
    );
}

#[test]
fn desktop_status_readonly() {
    let fx = Fx::new();
    let d = fx.p("home/Desktop");
    fs::set_permissions(&d, fs::Permissions::from_mode(0o555)).unwrap();
    let s = desktop_status(&fx.dirs());
    fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(s, DesktopStatus::ReadOnly(d.clone()));
    assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
}

#[test]
fn create_desktop_and_menu_modes() {
    let fx = Fx::new();
    let v = create(
        &fx.dirs(),
        &entry(Kind::Executable("/bin/x".into())),
        true,
        true,
    )
    .unwrap();
    assert_eq!(
        v,
        vec![
            fx.p("home/Desktop/aliadesk-x.desktop"),
            fx.p("home/.local/share/applications/aliadesk-x.desktop")
        ]
    );
    assert_eq!(mode(&v[0]), 0o755);
    assert_eq!(mode(&v[1]), 0o644);
    let l = list_managed(&fx.dirs());
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].name, "X");
    assert_eq!(l[0].exec_target, Some(PathBuf::from("/bin/x")));
}

#[test]
fn update_refuses_foreign() {
    let fx = Fx::new();
    let t = fx.p("home/Desktop/f.desktop");
    fs::write(&t, "[Desktop Entry]\nName=F\n").unwrap();
    let m = Managed {
        path: t.clone(),
        location: Location::Desktop,
        name: "F".into(),
        icon: None,
        source: None,
        appimage: false,
        exec_target: None,
    };
    let r = update(&m, &entry(Kind::Executable("/bin/x".into())));
    assert!(matches!(r, Err(CoreError::NotManaged(_))));
    assert_eq!(fs::read_to_string(&t).unwrap(), "[Desktop Entry]\nName=F\n");
    assert!(matches!(
        remove(&fx.dirs(), &m),
        Err(CoreError::NotManaged(_))
    ));
}

#[test]
fn update_and_remove_own() {
    let fx = Fx::new();
    let v = create(
        &fx.dirs(),
        &entry(Kind::Executable("/bin/x".into())),
        false,
        true,
    )
    .unwrap();
    let m = list_managed(&fx.dirs()).remove(0);
    let mut e = load(&m).unwrap();
    e.name = "Y".into();
    update(&m, &e).unwrap();
    assert_eq!(mode(&v[0]), 0o644);
    assert_eq!(load(&m).unwrap().name, "Y");
    remove(&fx.dirs(), &m).unwrap();
    assert!(!v[0].exists());
}

#[test]
fn create_rolls_back_desktop_on_menu_error() {
    let fx = Fx::new();
    let menu = fx.p("home/.local/share/applications");
    fs::remove_dir(&menu).unwrap();
    fs::write(&menu, "i am a file").unwrap();
    let r = create(
        &fx.dirs(),
        &entry(Kind::Executable("/bin/x".into())),
        true,
        true,
    );
    assert!(r.is_err());
    assert!(!fx.p("home/Desktop/aliadesk-x.desktop").exists());
}

#[test]
fn create_same_name_twice_gets_suffix() {
    let fx = Fx::new();
    let e = entry(Kind::Executable("/bin/x".into()));
    let a = create(&fx.dirs(), &e, true, false).unwrap();
    let b = create(&fx.dirs(), &e, true, false).unwrap();
    assert_eq!(a[0].file_name().unwrap(), "aliadesk-x.desktop");
    assert_eq!(b[0].file_name().unwrap(), "aliadesk-x-2.desktop");
    // foreign file blocks a name in either dir: same suffix for both
    fs::write(
        fx.p("home/.local/share/applications/aliadesk-x-3.desktop"),
        "f",
    )
    .unwrap();
    let c = create(&fx.dirs(), &e, true, true).unwrap();
    assert_eq!(c[0].file_name().unwrap(), "aliadesk-x-4.desktop");
    assert_eq!(c[1].file_name().unwrap(), "aliadesk-x-4.desktop");
}

/// A desktop-only and a menu-only entry with the same name must not share a file name,
/// or the list would pair two unrelated entries into one row.
#[test]
fn create_reserves_the_name_in_both_folders() {
    let fx = Fx::new();
    let e = entry(Kind::Executable("/home/x/bin/run".into()));
    let a = create(&fx.dirs(), &e, true, false).unwrap();
    let b = create(&fx.dirs(), &e, false, true).unwrap();
    assert_eq!(a[0].file_name().unwrap(), "aliadesk-x.desktop");
    assert_eq!(b[0].file_name().unwrap(), "aliadesk-x-2.desktop");
}

/// The desktop copy of an own menu entry shares its file name, so the list pairs the two
/// by name even when another entry has the same name and program.
#[test]
fn desktop_copy_keeps_the_menu_file_name() {
    let fx = Fx::new();
    let e = entry(Kind::Executable("/home/x/bin/run".into()));
    create(&fx.dirs(), &e, false, true).unwrap();
    let second = create(&fx.dirs(), &e, false, true).unwrap().remove(0);
    let menu = list_managed(&fx.dirs())
        .into_iter()
        .find(|m| m.path == second)
        .unwrap();
    append(&second, "StartupWMClass=menu\n");
    let copy = copy_to_desktop(&fx.dirs(), &menu).unwrap();
    assert_eq!(copy, fx.p("home/Desktop/aliadesk-x-2.desktop"));
    let text = fs::read_to_string(&copy).unwrap();
    assert!(text.contains("StartupWMClass=menu\n"), "{text}");
    assert_eq!(mode(&copy), 0o755);
    let listed = list_managed(&fx.dirs());
    assert_eq!(
        load(listed.iter().find(|m| m.path == copy).unwrap()).unwrap(),
        e
    );
    // a foreign file of that name is never replaced
    fs::remove_file(&copy).unwrap();
    fs::write(&copy, "foreign").unwrap();
    assert!(matches!(
        copy_to_desktop(&fx.dirs(), &menu),
        Err(CoreError::Exists(_))
    ));
    assert_eq!(fs::read_to_string(&copy).unwrap(), "foreign");
}

#[test]
fn load_terminal_wrapped_roundtrip() {
    let fx = Fx::new();
    let mut e = entry(Kind::Executable("/home/x/my script.sh".into()));
    e.terminal = true;
    create(&fx.dirs(), &e, false, true).unwrap();
    let m = list_managed(&fx.dirs()).remove(0);
    assert_eq!(m.exec_target, Some(PathBuf::from("/home/x/my script.sh")));
    assert_eq!(load(&m).unwrap(), e);
}

#[test]
fn load_roundtrips_render() {
    let fx = Fx::new();
    let kinds = [
        Kind::AppImage("/home/x/Apps/a b.AppImage".into()),
        Kind::Executable("/home/x/bin/run".into()),
        Kind::Open("/home/x/Doc.pdf".into()),
        Kind::Url("https://example.org/a?b=1&c=2".into()),
    ];
    for (i, k) in kinds.into_iter().enumerate() {
        let mut e = entry(k.clone());
        e.name = format!("Name {i} \\ back");
        e.comment = Some("Kommentar".into());
        e.categories = vec!["Utility".into(), "Office".into()];
        if matches!(k, Kind::AppImage(_) | Kind::Executable(_)) {
            e.workdir = Some("/home/x".into());
            // An icon file in the tempdir, so the test doesn't depend on the host's icon theme.
            let icon = fx.p("icon.png");
            fs::write(&icon, b"png").unwrap();
            e.icon = Some(icon.to_str().unwrap().into());
        }
        let v = create(&fx.dirs(), &e, false, true).unwrap();
        let m = list_managed(&fx.dirs())
            .into_iter()
            .find(|m| m.path == v[0])
            .unwrap();
        assert_eq!(m.appimage, matches!(k, Kind::AppImage(_)));
        assert_eq!(load(&m).unwrap(), e, "{k:?}");
    }
}

#[test]
fn list_skips_symlinks_and_foreign() {
    let fx = Fx::new();
    let v = create(
        &fx.dirs(),
        &entry(Kind::Executable("/bin/x".into())),
        true,
        false,
    )
    .unwrap();
    std::os::unix::fs::symlink(&v[0], fx.p("home/Desktop/link.desktop")).unwrap();
    fs::write(
        fx.p("home/Desktop/readme.txt"),
        "[Desktop Entry]\nX-AliaDesk-Managed=true\n",
    )
    .unwrap();
    assert_eq!(list_managed(&fx.dirs()).len(), 1);
}

#[test]
fn load_roundtrips_special_chars() {
    let fx = Fx::new();
    let weird: PathBuf = "/tmp/x/Cost$5 \"q\" a\\b.AppImage".into();
    let kinds = [
        Kind::AppImage(weird.clone()),
        Kind::Executable(weird.clone()),
        Kind::Open(weird),
    ];
    for k in kinds {
        let mut e = entry(k.clone());
        e.name = "C:\\new".into();
        e.comment = Some("a\\sb".into());
        if !matches!(k, Kind::Open(_)) {
            e.workdir = Some("/tmp/x/w\\n".into());
        }
        let v = create(&fx.dirs(), &e, false, true).unwrap();
        let m = list_managed(&fx.dirs())
            .into_iter()
            .find(|m| m.path == v[0])
            .unwrap();
        assert_eq!(m.name, "C:\\new");
        assert!(m.exec_target.is_some(), "{k:?}");
        assert_eq!(load(&m).unwrap(), e, "{k:?}");
        update(&m, &e).unwrap();
        assert_eq!(load(&m).unwrap(), e, "{k:?} after update");
    }
}

fn managed_of(f: &Fx, kind: Kind) -> Managed {
    let p = create(&f.dirs(), &entry(kind), true, false).unwrap();
    let all = list_managed(&f.dirs());
    all.into_iter().find(|m| m.path == p[0]).unwrap()
}

#[test]
fn missing_file_folder_and_program_are_reported() {
    let f = Fx::new();
    let file = f.p("home/a.txt");
    fs::write(&file, "x").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    let dir = f.p("home/docs");
    fs::create_dir(&dir).unwrap();
    let all = [
        managed_of(&f, Kind::Open(file.clone())),
        managed_of(&f, Kind::Open(dir.clone())),
        managed_of(&f, Kind::Executable(file.clone())),
    ];
    assert!(all.iter().all(|m| !target_missing(m)));
    fs::remove_file(&file).unwrap();
    fs::remove_dir(&dir).unwrap();
    assert!(all.iter().all(target_missing));
}

#[test]
fn web_links_are_never_missing() {
    let f = Fx::new();
    let m = managed_of(&f, Kind::Url("https://example.org/a".into()));
    assert!(!target_missing(&m), "{:?}", m.exec_target);
}

/// Only "does not exist" counts, not "cannot look".
#[test]
fn unreadable_folder_is_not_missing() {
    let f = Fx::new();
    let dir = f.p("home/locked");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("a.txt"), "x").unwrap();
    let m = managed_of(&f, Kind::Open(dir.join("a.txt")));
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).unwrap();
    let root = fs::read_dir(&dir).is_ok();
    let missing = target_missing(&m);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(root || !missing);
}

fn append(p: &Path, extra: &str) {
    fs::write(p, fs::read_to_string(p).unwrap() + extra).unwrap();
}

#[test]
fn own_lines_survive_an_edit_in_each_file() {
    let fx = Fx::new();
    let v = create(
        &fx.dirs(),
        &entry(Kind::Executable("/bin/x".into())),
        true,
        true,
    )
    .unwrap();
    append(
        &v[0],
        "StartupWMClass=desk\n[Desktop Action n]\nName=N\nExec=/bin/x -n\n",
    );
    append(&v[1], "Name[de]=Iks\nStartupWMClass=menu\nTryExec=/bin/x\n");
    let save = || {
        for m in list_managed(&fx.dirs()) {
            let mut e = load(&m).unwrap();
            e.kind = Kind::Executable("/bin/y".into());
            update(&m, &e).unwrap();
        }
        [0, 1].map(|i| fs::read_to_string(&v[i]).unwrap())
    };
    let [desk, menu] = save();
    assert!(
        desk.contains("StartupWMClass=desk\n") && desk.contains("Exec=/bin/y -n\n"),
        "{desk}"
    );
    assert!(
        menu.contains("StartupWMClass=menu\n") && menu.contains("TryExec=/bin/y\n"),
        "{menu}"
    );
    assert!(menu.contains("Name[de]=Iks\n") && !desk.contains("Iks"));
    assert_eq!(save(), [desk, menu]);
    assert_eq!(list_managed(&fx.dirs()).len(), 2);
    assert_eq!((mode(&v[0]), mode(&v[1])), (0o755, 0o644));
}

#[test]
fn a_web_address_is_no_moved_file() {
    let fx = Fx::new();
    let url = "https://example.org/a";
    let v = create(&fx.dirs(), &entry(Kind::Url(url.into())), true, false).unwrap();
    append(&v[0], &format!("X-Home={url}\n"));
    let m = list_managed(&fx.dirs()).remove(0);
    update(&m, &entry(Kind::Executable("/bin/y".into()))).unwrap();
    assert!(
        fs::read_to_string(&v[0])
            .unwrap()
            .contains(&format!("X-Home={url}\n"))
    );
}

#[test]
fn still_names_sees_every_spelling_of_a_path() {
    let fx = Fx::new();
    let f = fx.p("a.desktop");
    let hit = |line: &str, old: &str, new: &str| {
        fs::write(&f, format!("[Desktop Entry]\n{line}\n")).unwrap();
        still_names(&f, Path::new(old), Path::new(new))
    };
    assert!(hit("TryExec=/x/Meine\\sApp", "/x/Meine App", "/x/Neu"));
    assert!(hit("Exec=\"/x/App\" -n", "/x/App", "/x/Neu"));
    assert!(hit("Exec=a --file=/x//App", "/x/App", "/x/Neu"));
    assert!(!hit("Exec=\"/x/App-1.3\"", "/x/App", "/x/App-1.3"));
    // a bare name is found through PATH, but a title is no file
    assert!(hit("TryExec=App-1.AppImage", "/x/App-1.AppImage", "/x/N"));
    assert!(hit(
        "Exec=\"App-1.AppImage\" -n",
        "/x/App-1.AppImage",
        "/x/N"
    ));
    for word in [
        "a;App-1",
        "'App-1' -n",
        "(App-1)",
        r"a;\tApp-1",
        r"a\nApp-1\nb",
        r"/x/App-1\rb",
    ] {
        let line = format!("Exec=sh -c \"{word}\"");
        assert!(hit(&line, "/x/App-1", "/x/N"), "{line}");
    }
    // an escaped backslash before a letter is no tab, in the line or in the name
    assert!(hit(r#"Exec=sh -c "\\tool""#, "/x/tool", "/x/N"));
    assert!(hit(r#"Exec="/x/a\\\\tb""#, r"/x/a\tb", "/x/N"));
    assert!(!hit("Exec=LM-App", "/x/App", "/x/N"));
    assert!(!hit("Name=App", "/x/App", "/x/N"));
    // the old name inside the new path is not the old file
    assert!(!hit("Exec=\"/x/App 1.8\"", "/x/App", "/x/App 1.8"));
    assert!(!hit("Exec=\"/x/App/App-1.8\"", "/x/App", "/x/App/App-1.8"));
    assert!(hit("TryExec=/x/App", "/x/App", "/x/App 1.8"));
    assert!(hit("TryExec=/x/App 1.8", "/x/App 1.8", "/x/App"));
    // same file name in another folder: only the full path tells them apart
    assert!(hit("TryExec=/x/App", "/x/App", "/y/x/App"));
    assert!(!hit("Exec=\"/y/x/App\"", "/x/App", "/y/x/App"));
}
