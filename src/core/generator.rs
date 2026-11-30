// SPDX-License-Identifier: GPL-3.0-or-later
//! Turns user choices into .desktop text. Every Exec goes through `build_exec` + `escape_value`.
use super::entry::{APPIMAGE_KEY, Kind, MANAGED_KEY, NewEntry, SOURCE_KEY};
use super::error::{CoreError, Result};
use super::escape::{build_exec, escape_value};
use super::icons::icon_or_fallback;
use super::sanitize::{sanitize_file_name, validate_url};
use std::path::Path;

pub const TERMINAL_WRAP: Option<&[&str]> = Some(&["cosmic-term", "-e"]);

const CATEGORIES: [&str; 12] = [
    "AudioVideo",
    "Audio",
    "Video",
    "Development",
    "Education",
    "Game",
    "Graphics",
    "Network",
    "Office",
    "Science",
    "Settings",
    "System",
];

fn utf8(p: &Path) -> Result<&str> {
    p.to_str()
        .ok_or_else(|| CoreError::Invalid("path is not valid UTF-8".into()))
}

pub fn render(e: &NewEntry) -> Result<String> {
    if e.name.trim().is_empty() {
        return Err(CoreError::Invalid("empty name".into()));
    }
    // Utility is the only allowed category outside CATEGORIES (the 13th).
    if let Some(c) = e
        .categories
        .iter()
        .find(|c| *c != "Utility" && !CATEGORIES.contains(&c.as_str()))
    {
        return Err(CoreError::Invalid(format!("category {c}")));
    }
    let (exec, terminal_key, is_appimage) = match &e.kind {
        Kind::AppImage(p) | Kind::Executable(p) => {
            let program = utf8(p)?;
            let is_appimage = matches!(e.kind, Kind::AppImage(_));
            match (e.terminal, TERMINAL_WRAP) {
                (true, Some(w)) => {
                    let mut args = w[1..].to_vec();
                    args.push(program);
                    (build_exec(w[0], &args)?, false, is_appimage)
                }
                (t, _) => (build_exec(program, &[])?, t, is_appimage),
            }
        }
        Kind::Open(p) => (build_exec("xdg-open", &[utf8(p)?])?, false, false),
        Kind::Url(u) => (build_exec("xdg-open", &[&validate_url(u)?])?, false, false),
    };
    let mut out = format!(
        "[Desktop Entry]\nType=Application\nVersion=1.5\nName={}\n",
        escape_value(&e.name)?
    );
    if let Some(c) = &e.comment {
        out += &format!("Comment={}\n", escape_value(c)?);
    }
    out += &format!("Exec={}\n", escape_value(&exec)?);
    if let (Some(w), Kind::AppImage(_) | Kind::Executable(_)) = (&e.workdir, &e.kind) {
        out += &format!("Path={}\n", escape_value(utf8(w)?)?);
    }
    if terminal_key {
        out += "Terminal=true\n";
    }
    out += &format!(
        "Icon={}\n",
        escape_value(&icon_or_fallback(e.icon.as_deref()))?
    );
    if !e.categories.is_empty() {
        out += &format!("Categories={};\n", escape_value(&e.categories.join(";"))?);
    }
    out += &format!("{MANAGED_KEY}=true\n");
    if is_appimage {
        out += &format!("{APPIMAGE_KEY}=true\n");
    }
    Ok(out)
}

pub fn render_copy(original: &str, source_id: &str) -> Result<String> {
    let id = sanitize_file_name(source_id)?;
    if !id.ends_with(".desktop") {
        return Err(CoreError::Invalid("source id must end in .desktop".into()));
    }
    let markers = format!("{MANAGED_KEY}=true\n{SOURCE_KEY}={}\n", escape_value(&id)?);
    let mut out = String::new();
    let mut in_entry = false;
    let mut seen = false;
    let mut insert_at = None; // byte offset after the last non-empty line of the group
    for line in original.split_inclusive('\n') {
        if line.trim_start().starts_with("X-AliaDesk-") {
            continue;
        }
        if line.trim_end().starts_with('[') {
            in_entry = !seen && line.trim_end() == "[Desktop Entry]";
            seen |= in_entry;
        }
        out += line;
        if in_entry && !line.trim().is_empty() {
            if !out.ends_with('\n') {
                out.push('\n');
            }
            insert_at = Some(out.len());
        }
    }
    let at = insert_at.ok_or_else(|| CoreError::Invalid("no [Desktop Entry] group".into()))?;
    out.insert_str(at, &markers);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::error::CoreError;
    use crate::core::escape::split_exec;
    use freedesktop_desktop_entry::DesktopEntry;
    use std::path::PathBuf;

    fn base(kind: Kind) -> NewEntry {
        NewEntry {
            kind,
            name: "Mein Skript".into(),
            comment: None,
            icon: None,
            categories: vec![],
            terminal: false,
            workdir: None,
        }
    }

    fn parse(s: &str) -> DesktopEntry {
        DesktopEntry::from_str("x.desktop", s, None::<&[&str]>).unwrap()
    }

    fn exec_line(s: &str) -> &str {
        s.lines().find_map(|l| l.strip_prefix("Exec=")).unwrap()
    }

    #[test]
    fn render_executable_terminal_path() {
        let mut e = base(Kind::Executable(PathBuf::from(
            "/home/x/bin/mein skript.sh",
        )));
        e.terminal = true;
        e.workdir = Some(PathBuf::from("/home/x/bin"));
        let out = render(&e).unwrap();
        let d = parse(&out);
        assert!(d.exec().is_some());
        assert_eq!(
            split_exec(exec_line(&out)).unwrap(),
            ["cosmic-term", "-e", "/home/x/bin/mein skript.sh"]
        );
        assert!(!out.lines().any(|l| l.starts_with("Terminal=")));
        assert!(out.lines().any(|l| l == "Path=/home/x/bin"));
        assert!(out.lines().any(|l| l == "X-AliaDesk-Managed=true"));
        assert!(!out.contains(APPIMAGE_KEY));
        assert!(!out.contains("Comment="));
    }

    #[test]
    fn render_url_uses_xdg_open() {
        let out = render(&base(Kind::Url("https://example.org/a?b=1&c=2".into()))).unwrap();
        assert!(!out.contains("Type=Link"));
        let argv = split_exec(exec_line(&out)).unwrap();
        assert_eq!(argv[0], "xdg-open");
        assert_eq!(argv.len(), 2);
        assert!(argv[1].starts_with("https://example.org/"));
        assert!(!out.contains("Path="));
        assert!(out.contains("Icon=application-x-executable"));
    }

    #[test]
    fn render_open_and_categories() {
        let mut e = base(Kind::Open(PathBuf::from("/home/x/Doc.pdf")));
        e.categories = vec!["Utility".into(), "Office".into()];
        e.comment = Some("Hi".into());
        let out = render(&e).unwrap();
        assert!(out.contains("Categories=Utility;Office;\n"));
        assert!(out.contains("Comment=Hi\n"));
        assert_eq!(
            split_exec(exec_line(&out)).unwrap(),
            ["xdg-open", "/home/x/Doc.pdf"]
        );
    }

    #[test]
    fn render_rejects_bad_category_and_empty_name() {
        let mut e = base(Kind::Url("https://example.org".into()));
        e.categories = vec!["Evil;Exec=x".into()];
        assert!(matches!(render(&e), Err(CoreError::Invalid(_))));
        let mut e = base(Kind::Url("https://example.org".into()));
        e.name = String::new();
        assert!(matches!(render(&e), Err(CoreError::Invalid(_))));
    }

    #[test]
    fn render_appimage_has_both_markers() {
        let out = render(&base(Kind::AppImage(PathBuf::from(
            "/home/x/Applications/A.AppImage",
        ))))
        .unwrap();
        assert!(out.lines().any(|l| l == "X-AliaDesk-Managed=true"));
        assert!(out.lines().any(|l| l == "X-AliaDesk-AppImage-Managed=true"));
        assert!(!out.contains("Terminal="));
    }

    #[test]
    fn render_terminal_without_wrap_would_use_key() {
        // the non-terminal case writes no Terminal key either
        let out = render(&base(Kind::Executable(PathBuf::from("/bin/true")))).unwrap();
        assert!(!out.contains("Terminal="));
    }

    const ORIG: &str = "[Desktop Entry]\nName=Firefox\nExec=firefox\nX-AliaDesk-Managed=true\nX-AliaDesk-Source=old.desktop\n\n[Desktop Action new-window]\nName=New\nExec=firefox -n\nX-AliaDesk-Junk=1\n";

    #[test]
    fn render_copy_keeps_actions_and_single_marker() {
        let out = render_copy(ORIG, "org.mozilla.firefox.desktop").unwrap();
        assert_eq!(out.matches("X-AliaDesk-Managed").count(), 1);
        assert_eq!(
            out.matches("X-AliaDesk-Source=org.mozilla.firefox.desktop")
                .count(),
            1
        );
        assert!(!out.contains("old.desktop") && !out.contains("Junk"));
        let m = out.find("X-AliaDesk-Managed").unwrap();
        assert!(m < out.find("[Desktop Action").unwrap());
        assert_eq!(
            out,
            "[Desktop Entry]\nName=Firefox\nExec=firefox\nX-AliaDesk-Managed=true\nX-AliaDesk-Source=org.mozilla.firefox.desktop\n\n[Desktop Action new-window]\nName=New\nExec=firefox -n\n"
        );
    }

    #[test]
    fn render_copy_strips_indented_and_localized_markers() {
        let orig = "[Desktop Entry]\nName=A\n X-AliaDesk-Managed=false\n\tX-AliaDesk-AppImage-Managed = true\nX-AliaDesk-Managed[de]=x\nX-AliaDesk-Source =b.desktop\n[Desktop Action a]\n  X-AliaDesk-Managed=x\nName=N\n";
        let out = render_copy(orig, "a.desktop").unwrap();
        assert_eq!(
            out,
            "[Desktop Entry]\nName=A\nX-AliaDesk-Managed=true\nX-AliaDesk-Source=a.desktop\n[Desktop Action a]\nName=N\n"
        );
    }

    #[test]
    fn render_copy_no_group_and_eof() {
        assert!(matches!(
            render_copy("[Other]\nA=b\n", "a.desktop"),
            Err(CoreError::Invalid(_))
        ));
        let out = render_copy("[Desktop Entry]\nName=A", "a.desktop").unwrap();
        assert_eq!(
            out,
            "[Desktop Entry]\nName=A\nX-AliaDesk-Managed=true\nX-AliaDesk-Source=a.desktop\n"
        );
    }

    #[test]
    fn render_copy_rejects_bad_ids() {
        for id in ["a\nX-Evil=1.desktop", "a.txt", "../a.desktop", ""] {
            assert!(render_copy(ORIG, id).is_err(), "{id:?}");
        }
    }
}
