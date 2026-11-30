// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings drawer: AppImage folder, hidden apps, opt-in folder scan.

use super::app::Message;
use super::config::Config;
use super::new_dialog::{PickTarget, warning};
use crate::fl;
use cosmic::prelude::*;
use cosmic::widget;
use std::path::{Component, Path, PathBuf};

/// Refuses `/`, the home folder itself and paths with `..` (compare canonical paths).
pub fn dir_allowed(dir: &Path, canon: &Path, home_canon: &Path) -> bool {
    !dir.components().any(|c| c == Component::ParentDir)
        && canon != Path::new("/")
        && canon != home_canon
}

/// The configured AppImage folder if allowed, else `~/Applications`. A hand-edited config
/// of `/` or the home folder must not widen what "Alles entfernen" may delete.
/// Canonicalizes, so call it off the UI thread.
pub fn appimage_dir(configured: Option<&Path>, home: &Path) -> PathBuf {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    configured
        .filter(|d| dir_allowed(d, &canon(d), &canon(home)))
        .map_or_else(|| home.join("Applications"), Path::to_path_buf)
}

/// `scan` is `None` until the user ran a scan; `dir_error` is a refused folder pick.
pub fn view<'a>(
    config: &'a Config,
    scan: Option<&'a [PathBuf]>,
    dir_error: Option<&str>,
    busy: bool,
) -> Element<'a, Message> {
    let space = cosmic::theme::spacing();
    let dir = config
        .appimage_dir
        .as_ref()
        .map_or_else(|| fl!("appimage-dir-default"), |p| p.display().to_string());
    let found = scan.map(|files| {
        if files.is_empty() {
            return widget::text::body(fl!("scan-empty")).into();
        }
        files
            .iter()
            .fold(widget::list_column(), |c, p| {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                c.add(widget::settings::item(
                    name,
                    widget::button::standard(fl!("integrate"))
                        .on_press_maybe((!busy).then(|| Message::Integrate(p.clone()))),
                ))
            })
            .into()
    });
    widget::column::with_capacity(7)
        .spacing(space.space_s)
        .push(widget::text::heading(fl!("appimage-dir")))
        .push(widget::text::body(dir))
        .push(
            widget::button::standard(fl!("pick-folder"))
                .on_press(Message::PickFile(PickTarget::AppImageDir)),
        )
        .push_maybe(dir_error.map(|e| warning(e.to_owned())))
        .push(
            widget::toggler(config.show_hidden)
                .label(fl!("show-hidden"))
                .on_toggle(Message::SetShowHidden),
        )
        .push(widget::button::standard(fl!("scan")).on_press(Message::ScanAppImages))
        .push_maybe(found.map(|f: Element<'a, Message>| f))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appimage_folder_must_not_be_root_or_home() {
        let home = Path::new("/home/u");
        let ok = |d: &str, c: &str| dir_allowed(Path::new(d), Path::new(c), home);
        assert!(ok("/home/u/Applications", "/home/u/Applications"));
        assert!(ok("/mnt/data/apps", "/mnt/data/apps"));
        assert!(!ok("/", "/"));
        assert!(!ok("/home/u", "/home/u"));
        assert!(!ok("/home/u/link-to-home", "/home/u"), "a symlink to home");
        assert!(
            !ok("/home/u/new/..", "/home/u/new/.."),
            "not resolvable, has .."
        );
    }
}
