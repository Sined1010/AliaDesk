// SPDX-License-Identifier: GPL-3.0-or-later
//! Icon value checks: theme name or absolute file path.
use std::path::{Path, PathBuf};

pub const FALLBACK_ICON: &str = "application-x-executable";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconCheck {
    Theme(String),
    File(PathBuf),
    Unsupported(PathBuf),
    Missing(PathBuf),
}

pub fn check_icon(value: &str) -> IconCheck {
    if !value.contains('/') {
        return match freedesktop_icons::lookup(value).find() {
            Some(_) => IconCheck::Theme(value.to_owned()),
            None => IconCheck::Missing(PathBuf::from(value)),
        };
    }
    let p = Path::new(value);
    if !p.is_absolute() || !p.is_file() {
        return IconCheck::Missing(p.to_path_buf());
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("svg" | "png" | "xpm") => IconCheck::File(p.to_path_buf()),
        _ => IconCheck::Unsupported(p.to_path_buf()),
    }
}

pub fn icon_or_fallback(value: Option<&str>) -> String {
    match value {
        Some(v) if matches!(check_icon(v), IconCheck::Theme(_) | IconCheck::File(_)) => {
            v.to_owned()
        }
        _ => FALLBACK_ICON.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_checks() {
        assert!(matches!(
            check_icon("aliadesk-does-not-exist-xyz"),
            IconCheck::Missing(_)
        ));
        let d = tempfile::tempdir().unwrap();
        let png = d.path().join("a.png");
        let ico = d.path().join("a.ico");
        let up = d.path().join("B.SVG");
        for p in [&png, &ico, &up] {
            std::fs::write(p, b"x").unwrap();
        }
        assert_eq!(
            check_icon(png.to_str().unwrap()),
            IconCheck::File(png.clone())
        );
        assert_eq!(
            check_icon(up.to_str().unwrap()),
            IconCheck::File(up.clone())
        );
        assert_eq!(
            check_icon(ico.to_str().unwrap()),
            IconCheck::Unsupported(ico.clone())
        );
        assert!(matches!(check_icon("/x/y.svg"), IconCheck::Missing(_)));
        assert!(matches!(check_icon("rel/a.png"), IconCheck::Missing(_)));
    }

    #[test]
    fn fallback() {
        let d = tempfile::tempdir().unwrap();
        let png = d.path().join("a.png");
        let ico = d.path().join("a.ico");
        std::fs::write(&png, b"x").unwrap();
        std::fs::write(&ico, b"x").unwrap();
        assert_eq!(icon_or_fallback(None), FALLBACK_ICON);
        assert_eq!(
            icon_or_fallback(Some(png.to_str().unwrap())),
            png.to_str().unwrap()
        );
        assert_eq!(icon_or_fallback(Some(ico.to_str().unwrap())), FALLBACK_ICON);
        assert_eq!(icon_or_fallback(Some("/nope.png")), FALLBACK_ICON);
    }
}
