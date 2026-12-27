// SPDX-License-Identifier: GPL-3.0-or-later
use aliadesk::core::entry::{AppEntry, Format};
use aliadesk::core::paths::XdgDirs;
use aliadesk::core::scanner::{installed_ids, scan};
use std::fs;
use std::path::PathBuf;

struct Fx {
    tmp: tempfile::TempDir,
}

impl Fx {
    fn new() -> Self {
        Self {
            tmp: tempfile::tempdir().unwrap(),
        }
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.tmp.path().join(rel)
    }
    fn put(&self, rel: &str, body: &str) -> PathBuf {
        let f = self.p(rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, body).unwrap();
        f
    }
    fn dirs(&self) -> XdgDirs {
        XdgDirs {
            home: self.p("home"),
            data_home: self.p("home/.local/share"),
            config_home: self.p("home/.config"),
            data_dirs: vec![self.p("usr/share")],
            extra_app_dirs: vec![
                self.p("var/lib/flatpak/exports/share/applications"),
                self.p("var/lib/snapd/desktop/applications"),
            ],
            desktop: None,
            desktops: vec!["pop".into(), "COSMIC".into()],
        }
    }
    fn scan(&self) -> Vec<AppEntry> {
        scan(&self.dirs(), &[])
    }
}

fn app(name: &str, extra: &str) -> String {
    format!("[Desktop Entry]\nType=Application\nName={name}\nExec=x\n{extra}")
}

const USER: &str = "home/.local/share/applications";
const SYS: &str = "usr/share/applications";

#[test]
fn user_overrides_system_by_id() {
    let fx = Fx::new();
    fx.put(&format!("{SYS}/foo.desktop"), &app("Sys", ""));
    fx.put(&format!("{USER}/foo.desktop"), &app("Usr", ""));
    let r = fx.scan();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].name, "Usr");
    assert_eq!(r[0].format, Format::User);
}

#[test]
fn hidden_user_entry_shadows_system() {
    let fx = Fx::new();
    fx.put(&format!("{SYS}/foo.desktop"), &app("Sys", ""));
    fx.put(&format!("{USER}/foo.desktop"), &app("Usr", "Hidden=true\n"));
    let r = fx.scan();
    assert_eq!(r.len(), 1);
    assert!(r[0].hidden);
}

#[test]
fn nodisplay_flagged() {
    let fx = Fx::new();
    fx.put(&format!("{SYS}/a.desktop"), &app("A", "NoDisplay=true\n"));
    fx.put(&format!("{SYS}/b.desktop"), &app("B", ""));
    let r = fx.scan();
    assert!(r[0].hidden);
    assert!(!r[1].hidden);
}

#[test]
fn type_link_dropped() {
    let fx = Fx::new();
    fx.put(
        &format!("{SYS}/l.desktop"),
        "[Desktop Entry]\nType=Link\nName=L\nURL=http://x\n",
    );
    fx.put(&format!("{SYS}/n.desktop"), "[Desktop Entry]\nName=N\n");
    assert!(fx.scan().is_empty());
}

#[test]
fn subdir_id() {
    let fx = Fx::new();
    fx.put(&format!("{SYS}/kde/foo.desktop"), &app("Foo", ""));
    assert_eq!(fx.scan()[0].id, "kde-foo.desktop");
}

#[test]
fn badges() {
    let fx = Fx::new();
    fx.put(
        "var/lib/flatpak/exports/share/applications/fp.desktop",
        &app("Fp", ""),
    );
    fx.put(
        "var/lib/snapd/desktop/applications/sn.desktop",
        &app("Sn", "X-SnapInstanceName=sn\n"),
    );
    fx.put(
        &format!("{SYS}/ai.desktop"),
        &app("Ai", "X-AppImage-Version=1\n"),
    );
    fx.put(&format!("{USER}/us.desktop"), &app("Us", ""));
    fx.put(&format!("{SYS}/sy.desktop"), &app("Sy", ""));
    let r = fx.scan();
    let f = |id: &str| r.iter().find(|e| e.id == id).unwrap().format;
    assert_eq!(f("fp.desktop"), Format::Flatpak);
    assert_eq!(f("sn.desktop"), Format::Snap);
    assert_eq!(f("ai.desktop"), Format::AppImage);
    assert_eq!(f("us.desktop"), Format::User);
    assert_eq!(f("sy.desktop"), Format::System);
}

#[test]
fn appimage_by_exec_and_flatpak_by_key() {
    let fx = Fx::new();
    fx.put(
        &format!("{USER}/a.desktop"),
        "[Desktop Entry]\nType=Application\nName=A\nExec=/h/Foo.AppImage --x\n",
    );
    fx.put(&format!("{SYS}/f.desktop"), &app("F", "X-Flatpak=org.f\n"));
    let r = fx.scan();
    assert_eq!(r[0].format, Format::AppImage);
    assert_eq!(r[1].format, Format::Flatpak);
}

#[test]
fn localized_name() {
    let fx = Fx::new();
    fx.put(
        &format!("{SYS}/c.desktop"),
        &app("Calc", "Name[de]=Rechner\n"),
    );
    let r = scan(&fx.dirs(), &["de".to_string()]);
    assert_eq!(r[0].name, "Rechner");
}

/// The parser library panics on this one, which used to leave the whole list empty.
#[test]
fn a_file_the_parser_panics_on_is_skipped() {
    let fx = Fx::new();
    let bad = app("Bad", "X-Ubuntu-Gettext-Domain=\0z\n");
    fx.put(&format!("{SYS}/bad.desktop"), &bad);
    fx.put(&format!("{SYS}/ok.desktop"), &app("Ok", ""));
    let ids: Vec<_> = fx.scan().into_iter().map(|a| a.id).collect();
    assert_eq!(ids, ["ok.desktop"]);
}

#[test]
fn apps_for_other_desktops_are_hidden() {
    let fx = Fx::new();
    for (id, extra) in [
        ("a", "OnlyShowIn=GNOME;Unity;\n"),
        ("b", "OnlyShowIn=COSMIC\n"),
        ("c", "NotShowIn=KDE;COSMIC;\n"),
        ("d", "NotShowIn=KDE;\n"),
    ] {
        fx.put(&format!("{SYS}/{id}.desktop"), &app(id, extra));
    }
    let hidden = |d: &XdgDirs| -> Vec<bool> { scan(d, &[]).iter().map(|a| a.hidden).collect() };
    assert_eq!(hidden(&fx.dirs()), [true, false, true, false]);
    let unknown = XdgDirs {
        desktops: vec![],
        ..fx.dirs()
    };
    assert_eq!(
        hidden(&unknown),
        [false; 4],
        "unknown desktop: hide nothing"
    );
}

#[test]
fn broken_file_skipped() {
    let fx = Fx::new();
    fx.put(
        &format!("{SYS}/bad.desktop"),
        "\u{0}\u{1}not a desktop file",
    );
    fx.put(&format!("{SYS}/ok.desktop"), &app("Ok", ""));
    fs::write(fx.p(SYS).join("bin.desktop"), [0xff, 0xfe, 0x00]).unwrap();
    let r = fx.scan();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].id, "ok.desktop");
}

#[test]
fn follows_symlinked_entry() {
    let fx = Fx::new();
    let target = fx.put("store/real.desktop", &app("Real", ""));
    let dir = fx.p("var/lib/flatpak/exports/share/applications");
    fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(&target, dir.join("real.desktop")).unwrap();
    let r = fx.scan();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].format, Format::Flatpak);
    assert!(r[0].path.starts_with(&dir));
}

#[test]
fn minimal_hidden_override_without_type_shadows_system() {
    let fx = Fx::new();
    fx.put(&format!("{SYS}/foo.desktop"), &app("Sys", ""));
    fx.put(
        &format!("{USER}/foo.desktop"),
        "[Desktop Entry]\nHidden=true\n",
    );
    assert!(fx.scan().is_empty());
}

#[test]
fn appimage_by_quoted_exec() {
    let fx = Fx::new();
    fx.put(
        &format!("{USER}/q.desktop"),
        "[Desktop Entry]\nType=Application\nName=Q\nExec=\"/opt/My App.AppImage\" %U\n",
    );
    assert_eq!(fx.scan()[0].format, Format::AppImage);
}

/// An AppImage imported in place may have any file name; our marker still says what it is.
#[test]
fn appimage_marker_counts_even_without_suffix() {
    let fx = Fx::new();
    fx.put(
        &format!("{USER}/aliadesk-tool.desktop"),
        "[Desktop Entry]\nType=Application\nName=T\nExec=\"/h/bin/tool\"\nX-AliaDesk-Managed=true\nX-AliaDesk-AppImage-Managed=true\n",
    );
    fx.put(
        &format!("{USER}/aliadesk-script.desktop"),
        "[Desktop Entry]\nType=Application\nName=S\nExec=\"/h/bin/s\"\nX-AliaDesk-Managed=true\nX-AliaDesk-AppImage-Managed=false\n",
    );
    let r = fx.scan();
    let f = |n: &str| r.iter().find(|a| a.name == n).unwrap().format;
    assert_eq!(f("T"), Format::AppImage);
    assert_eq!(f("S"), Format::User);
}

#[test]
fn installed_ids_include_hidden_and_broken_files() {
    let f = Fx::new();
    f.put("usr/share/applications/a.desktop", &app("A", ""));
    f.put(
        "usr/share/applications/kde/hidden.desktop",
        &app("H", "Hidden=true\nNoDisplay=true\n"),
    );
    f.put("usr/share/applications/broken.desktop", "not a launcher");
    f.put(
        "home/.local/share/applications/link.desktop",
        "[Desktop Entry]\nType=Link\nName=L\nURL=https://example.org\n",
    );
    let mut ids: Vec<_> = installed_ids(&f.dirs()).into_iter().collect();
    ids.sort();
    assert_eq!(
        ids,
        [
            "a.desktop",
            "broken.desktop",
            "kde-hidden.desktop",
            "link.desktop"
        ]
    );
}
