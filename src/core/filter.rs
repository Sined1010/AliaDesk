// SPDX-License-Identifier: GPL-3.0-or-later
//! Which list rows are visible: filter bar, search text and the hidden switch.
use crate::core::entry::{AppEntry, Format};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    OnDesktop,
    System,
    Flatpak,
    Snap,
    AppImage,
    Own,
}

impl Filter {
    /// Filter bar order.
    pub const ALL: [Filter; 7] = [
        Filter::All,
        Filter::OnDesktop,
        Filter::System,
        Filter::Flatpak,
        Filter::Snap,
        Filter::AppImage,
        Filter::Own,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::OnDesktop => "on-desktop",
            Filter::System => "system",
            Filter::Flatpak => "flatpak",
            Filter::Snap => "snap",
            Filter::AppImage => "appimage",
            Filter::Own => "own",
        }
    }

    pub fn from_key(key: &str) -> Option<Filter> {
        Filter::ALL.into_iter().find(|f| f.key() == key)
    }
}

pub fn matches(
    app: &AppEntry,
    on_desktop: bool,
    own: bool,
    query: &str,
    filter: Filter,
    show_hidden: bool,
) -> bool {
    if app.hidden && !show_hidden && !on_desktop {
        return false;
    }
    let by_filter = match filter {
        Filter::All => true,
        Filter::OnDesktop => on_desktop,
        Filter::System => app.format == Format::System,
        Filter::Flatpak => app.format == Format::Flatpak,
        Filter::Snap => app.format == Format::Snap,
        Filter::AppImage => app.format == Format::AppImage,
        Filter::Own => own,
    };
    let q = query.trim().to_lowercase();
    let found = |s: &str| s.to_lowercase().contains(&q);
    by_filter && (q.is_empty() || found(&app.name) || app.comment.as_deref().is_some_and(found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn app(name: &str, comment: Option<&str>, format: Format, hidden: bool) -> AppEntry {
        AppEntry {
            id: format!("{name}.desktop"),
            name: name.into(),
            comment: comment.map(Into::into),
            icon: None,
            format,
            hidden,
            path: PathBuf::from("/x"),
        }
    }

    #[test]
    fn keys_round_trip() {
        for f in Filter::ALL {
            assert_eq!(Filter::from_key(f.key()), Some(f));
        }
        assert_eq!(Filter::from_key("bogus"), None);
        assert_eq!(Filter::from_key(""), None);
    }

    #[test]
    fn search_is_case_insensitive_over_name_and_comment() {
        let a = app("Firefox", Some("Web Browser"), Format::System, false);
        for q in ["", "fire", "FIREFOX", "web", "BROWSER", "  fox  "] {
            assert!(matches(&a, false, false, q, Filter::All, false), "{q:?}");
        }
        assert!(!matches(&a, false, false, "chrome", Filter::All, false));
        let no_comment = app("Gimp", None, Format::System, false);
        assert!(!matches(
            &no_comment,
            false,
            false,
            "web",
            Filter::All,
            false
        ));
    }

    #[test]
    fn each_filter() {
        let sys = app("A", None, Format::System, false);
        let flat = app("B", None, Format::Flatpak, false);
        let snap = app("C", None, Format::Snap, false);
        let img = app("D", None, Format::AppImage, false);
        let user = app("E", None, Format::User, false);
        let all = [&sys, &flat, &snap, &img, &user];
        let shown = |f: Filter, desk: bool, own: bool| -> Vec<String> {
            all.iter()
                .filter(|a| matches(a, desk, own, "", f, false))
                .map(|a| a.name.clone())
                .collect()
        };
        assert_eq!(shown(Filter::All, false, false), ["A", "B", "C", "D", "E"]);
        assert_eq!(shown(Filter::System, false, false), ["A"]);
        assert_eq!(shown(Filter::Flatpak, false, false), ["B"]);
        assert_eq!(shown(Filter::Snap, false, false), ["C"]);
        assert_eq!(shown(Filter::AppImage, false, false), ["D"]);
        assert!(shown(Filter::OnDesktop, false, false).is_empty());
        assert_eq!(shown(Filter::OnDesktop, true, false).len(), 5);
        assert!(shown(Filter::Own, false, false).is_empty());
        assert_eq!(shown(Filter::Own, false, true).len(), 5);
        // the search still applies on top of a filter
        assert!(!matches(&sys, true, false, "zzz", Filter::OnDesktop, false));
    }

    #[test]
    fn hidden_only_with_show_hidden() {
        let h = app("Hidden", None, Format::System, true);
        assert!(!matches(&h, false, true, "", Filter::All, false));
        // its shortcut is there to see, so the switch to remove it has to be, too
        assert!(matches(&h, true, true, "", Filter::All, false));
        assert!(matches(&h, true, true, "", Filter::OnDesktop, false));
        assert!(matches(&h, true, true, "", Filter::All, true));
        assert!(matches(&h, true, true, "hid", Filter::System, true));
    }
}
