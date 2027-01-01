// SPDX-License-Identifier: GPL-3.0-or-later
//! Turns user choices into .desktop text. Every Exec goes through `build_exec` + `escape_value`.
use super::entry::{APPIMAGE_KEY, Kind, MANAGED_KEY, NewEntry, SOURCE_KEY};
use super::error::{CoreError, Result};
use super::escape::{build_exec, escape_value, quote_arg};
use super::icons::icon_or_fallback;
use super::sanitize::{sanitize_file_name, validate_url};
use freedesktop_desktop_entry::DesktopEntry;
use std::path::Path;

pub const TERMINAL_WRAP: &[&str] = &["cosmic-term", "-e"];

/// The allowed menu categories.
pub const CATEGORIES: [&str; 13] = [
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
    "Utility",
];

fn utf8(p: &Path) -> Result<&str> {
    p.to_str()
        .ok_or_else(|| CoreError::Invalid("path is not valid UTF-8".into()))
}

pub fn render(e: &NewEntry) -> Result<String> {
    if e.name.trim().is_empty() {
        return Err(CoreError::Invalid("empty name".into()));
    }
    if let Some(c) = e
        .categories
        .iter()
        .find(|c| !CATEGORIES.contains(&c.as_str()))
    {
        return Err(CoreError::Invalid(format!("category {c}")));
    }
    let (exec, is_appimage) = match &e.kind {
        Kind::AppImage(p) | Kind::Executable(p) => {
            let program = utf8(p)?;
            let is_appimage = matches!(e.kind, Kind::AppImage(_));
            if e.terminal {
                let mut args = TERMINAL_WRAP[1..].to_vec();
                args.push(program);
                (build_exec(TERMINAL_WRAP[0], &args)?, is_appimage)
            } else {
                (build_exec(program, &[])?, is_appimage)
            }
        }
        Kind::Open(p) => (build_exec("xdg-open", &[utf8(p)?])?, false),
        Kind::Url(u) => (build_exec("xdg-open", &[&validate_url(u)?])?, false),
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

/// The fields we always write anew. `Terminal` becomes a part of `Exec`.
const OWN_KEYS: [&str; 9] = [
    "Type",
    "Version",
    "Name",
    "Comment",
    "Exec",
    "Path",
    "Icon",
    "Categories",
    "Terminal",
];

/// `rendered` plus all lines and groups of `old` that are not ours. Translations stay while
/// their field keeps its value. `moved`: the started file, before and after.
pub fn merge(rendered: &str, old: &str, moved: Option<(&Path, &Path)>) -> Result<String> {
    let parse = |text: &str| {
        DesktopEntry::from_str("x.desktop", text, None::<&[&str]>)
            .map_err(|e| CoreError::Invalid(e.to_string()))
    };
    let (now, then) = (parse(rendered)?, parse(old)?);
    let foreign = |line: &str| {
        if line.trim_start().starts_with('#') {
            return true;
        }
        let key = line.split('=').next().unwrap_or_default().trim();
        let base = key.split('[').next().unwrap_or_default().trim_end();
        if key != base && ["Name", "Comment", "Icon"].contains(&base) {
            let value = now.desktop_entry(base);
            return value.is_some() && value == then.desktop_entry(base);
        }
        !base.starts_with("X-AliaDesk-") && !OWN_KEYS.contains(&base)
    };

    let (mut head, mut kept, mut blank, mut groups) = <(String, String, String, String)>::default();
    let mut in_entry = None; // `None` before the first group
    for line in old.split_inclusive('\n') {
        if line.trim_end().starts_with('[') {
            in_entry = Some(line.trim_end() == "[Desktop Entry]");
            if in_entry == Some(true) {
                continue;
            }
        }
        let part = match in_entry {
            None => &mut head,
            Some(false) => &mut groups,
            Some(true) if line.trim().is_empty() => &mut blank,
            Some(true) if foreign(line) => {
                kept += &std::mem::take(&mut blank);
                &mut kept
            }
            Some(true) => continue,
        };
        *part += line;
        if !line.ends_with('\n') {
            part.push('\n');
        }
    }
    if let Some((from, to)) = moved {
        for part in [&mut head, &mut kept, &mut groups] {
            *part = follow(part, from, to);
        }
    }

    // Our markers go last: the parser rejects a group whose last key follows its translation.
    let markers = rendered
        .find("\nX-AliaDesk-")
        .map_or(rendered.len(), |i| i + 1);
    let (fields, markers) = rendered.split_at(markers);
    let out = [&head, fields, &kept, markers, &blank, &groups].concat();
    // a file we could not read again would vanish from the list
    if parse(&out)?.desktop_entry(MANAGED_KEY) != Some("true") {
        return Err(CoreError::Invalid("marker missing".into()));
    }
    Ok(out)
}

/// Puts the path `to` in the place of `from` where it is a whole value or a whole word of an
/// `Exec` line. An unquoted path stays if the new one would need quotes, except in `TryExec`.
fn follow(text: &str, from: &Path, to: &Path) -> String {
    let quoted = |p: &str| quote_arg(p).and_then(|q| escape_value(&q));
    let (Some(from), Some(to)) = (from.to_str(), to.to_str()) else {
        return text.to_owned();
    };
    let (Ok(quoted_from), Ok(quoted_to)) = (quoted(from), quoted(to)) else {
        return text.to_owned();
    };
    let (Ok(value_from), Ok(value_to)) = (escape_value(from), escape_value(to)) else {
        return text.to_owned();
    };
    let bare = to
        .chars()
        .all(|c| c.is_alphanumeric() || "/._+-".contains(c));
    let word = |w: &str| match w.trim() {
        t if t == quoted_from => w.replacen(&quoted_from, &quoted_to, 1),
        t if t == from && bare => w.replacen(from, to, 1),
        _ => w.to_owned(),
    };
    let line = |line: &str| match line.split_once('=') {
        _ if line.trim_start().starts_with('#') => line.to_owned(),
        // quotes inside quotes: too easy to get wrong
        Some((key, value)) if key.trim() == "Exec" && !value.contains("\\\"") => {
            let mut in_quotes = false;
            let words = value.split_inclusive(|c| {
                in_quotes ^= c == '"';
                c == ' ' && !in_quotes
            });
            format!("{key}={}", words.map(word).collect::<String>())
        }
        // a single path, no command: a space does not split it
        Some((key, value)) if key.trim() == "TryExec" && value.trim() == value_from => {
            format!("{key}={}", value.replacen(&value_from, &value_to, 1))
        }
        Some((key, value)) if key.trim() != "Exec" => format!("{key}={}", word(value)),
        _ => line.to_owned(),
    };
    text.split_inclusive('\n').map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::error::CoreError;
    use crate::core::escape::split_exec;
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

    fn script() -> String {
        render(&base(Kind::Executable("/home/x/bin/a".into()))).unwrap()
    }

    /// The parser rejects a group whose last key follows its own translation.
    #[test]
    fn merge_survives_a_translation_before_its_field() {
        let old = "[Desktop Entry]\nName=Mein Skript\nKeywords[de]=a;\nKeywords=b;\nX-AliaDesk-Managed=true\n[Desktop Action n]\nName=N\nExec=n\n";
        let out = merge(&script(), old, None).unwrap();
        assert_eq!(parse(&out).desktop_entry("Keywords"), Some("b;"));
        assert_eq!(parse(&out).desktop_entry(MANAGED_KEY), Some("true"));
    }

    #[test]
    fn merge_keeps_foreign_lines_and_is_stable() {
        let old = "# oben\n[Desktop Entry]\nName[de]=Skript\nName=Mein\\sSkript\nExec = \"/home/x/bin/a\"\nTerminal=true\n# Klasse\nStartupWMClass=foo\nIcon=application-x-executable\nX-AliaDesk-Source=x.desktop\nX-AliaDesk-Managed=true\n\n[Desktop Action n]\nName=Neu\nExec=foo -n";
        let out = merge(&script(), old, None).unwrap();
        assert_eq!(
            out,
            "# oben\n[Desktop Entry]\nType=Application\nVersion=1.5\nName=Mein Skript\nExec=\"/home/x/bin/a\"\nIcon=application-x-executable\nName[de]=Skript\n# Klasse\nStartupWMClass=foo\nX-AliaDesk-Managed=true\n\n[Desktop Action n]\nName=Neu\nExec=foo -n\n"
        );
        assert_eq!(merge(&script(), &out, None).unwrap(), out);
        assert_eq!(merge(&script(), &script(), None).unwrap(), script());
    }

    #[test]
    fn merge_drops_translations_of_changed_fields_only() {
        let mut e = base(Kind::Executable("/home/x/bin/a".into()));
        e.comment = Some("Hi".into());
        let old = render(&e).unwrap() + "Name[de]=N\nComment[de]=K\nPath=/o\nPath[de]=/x\n";
        e.name = "Neu".into();
        let out = merge(&render(&e).unwrap(), &old, None).unwrap();
        assert!(out.contains("Comment[de]=K\n"), "{out}");
        assert!(!out.contains("Name[de]") && !out.contains("Path"), "{out}");
        e.comment = None;
        // must stay readable: a translation without its field is a parser error
        let out = merge(&render(&e).unwrap(), &old, None).unwrap();
        assert!(!out.contains("Comment"), "{out}");
    }

    #[test]
    fn merge_handles_windows_line_ends() {
        let old = (script() + "StartupWMClass=foo\n").replace('\n', "\r\n");
        let out = merge(&script(), &old, None).unwrap();
        assert_eq!(out.matches("Exec=").count(), 1);
        assert_eq!(parse(&out).startup_wm_class(), Some("foo"));
    }

    #[test]
    fn merge_follows_a_moved_file() {
        let old = script()
            + "TryExec=/x/App\nX-Other=/x/App-1.2\nX-Deep=/y/x/App\nX-Below=/x/App/sub\n[Desktop Action n]\nName=N\nExec=\"/x/App\" -n\n";
        let to = |new: &str| {
            merge(&script(), &old, Some((Path::new("/x/App"), Path::new(new)))).unwrap()
        };
        let out = to("/x/App-1.3");
        for line in [
            "TryExec=/x/App-1.3\n",
            "X-Other=/x/App-1.2\n",
            "X-Deep=/y/x/App\n",
            "X-Below=/x/App/sub\n",
            "Exec=\"/x/App-1.3\" -n\n",
        ] {
            assert!(out.contains(line), "{line}{out}");
        }
        let out = to("/x/App neu");
        assert!(out.contains("TryExec=/x/App neu\n"), "{out}");
        assert!(out.contains("Exec=\"/x/App neu\" -n\n"), "{out}");
    }

    /// Only a whole path follows, and only once. Everything else stays as the user wrote it.
    #[test]
    fn merge_leaves_similar_paths_alone() {
        for (from, to, line, want) in [
            ("/x/Tool", "/x/Neu", "Exec=\"/x/Tool Editor\" -n", None),
            ("/x/Tool", "/x/Neu", "Exec=sh -c \"/x/Tool Editor\"", None),
            ("/x/notepad", "/x/kate", "TryExec=/x/notepad++", None),
            ("/x/App", "/x/Neu", "TryExec=/x/App (1).AppImage", None),
            ("/x/App", "/x/Neu", "X-Home=https://a.de/?f=/x/App", None),
            ("/", "/x/Neu", "Keywords=TCP / IP;", None),
            ("/x/App", "/x/Neu", "#TryExec=/x/App", None),
            ("/x/App", "/x/Neu", "# Exec=\"/x/App\" -n", None),
            // unquoted in a command, a space would split the path
            ("/x/App", "/x/App (1)", "Exec=env A=1 /x/App -n", None),
            ("/x/App", "/x/App (1)", "X-Start=/x/App", None),
            (
                "/x/App (1)",
                "/x/App\\2 (2)",
                "TryExec = /x/App (1)",
                Some("TryExec = /x/App\\\\2 (2)"),
            ),
            (
                "/x/App\\2 (2)",
                "/x/App (3)",
                "TryExec=/x/App\\\\2 (2)",
                Some("TryExec=/x/App (3)"),
            ),
            (
                "/x/App",
                "/x/App++",
                "Exec=\"/x/App\" -n",
                Some("Exec=\"/x/App++\" -n"),
            ),
            (
                "/x/App",
                "/x/Neu",
                "Exec=env A=1 /x/App -n",
                Some("Exec=env A=1 /x/Neu -n"),
            ),
        ] {
            let old = format!("{}[Desktop Action n]\nName=N\n{line}\n", script());
            let out = merge(&script(), &old, Some((Path::new(from), Path::new(to)))).unwrap();
            assert_eq!(out.lines().last(), Some(want.unwrap_or(line)));
        }
    }
}
