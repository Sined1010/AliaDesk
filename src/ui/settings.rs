// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings drawer: AppImage folder, hidden apps, opt-in folder scan.

use super::app::Message;
use super::config::Config;
use super::new_dialog::{PickTarget, warning};
use crate::fl;
use cosmic::prelude::*;
use cosmic::widget;
use std::path::{Component, Path, PathBuf};

/// Refuses `/`, the home folder, any folder above it and paths with `..` (compare canonical paths).
pub fn dir_allowed(dir: &Path, canon: &Path, home_canon: &Path) -> bool {
    !dir.components().any(|c| c == Component::ParentDir)
        && canon != Path::new("/")
        && !home_canon.starts_with(canon)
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

/// `dir_rejected`: the stored folder is not allowed and the default applies.
/// `scan` is `None` until the user ran a scan; `dir_error` is a refused folder pick;
/// `system_downloads` is the folder used while none is chosen.
pub fn view<'a>(
    config: &'a Config,
    dir_rejected: bool,
    scan: Option<&'a [PathBuf]>,
    dir_error: Option<&str>,
    system_downloads: Option<&Path>,
    busy: bool,
) -> Element<'a, Message> {
    let space = cosmic::theme::spacing();
    // show the folder actually in effect
    let (dir, ignored) = match &config.appimage_dir {
        Some(p) if !dir_rejected => (p.display().to_string(), None),
        Some(p) => (
            fl!("appimage-dir-default"),
            Some(fl!("appimage-dir-ignored", path = p.display().to_string())),
        ),
        None => (fl!("appimage-dir-default"), None),
    };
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
    let buttons = widget::row::with_capacity(2)
        .spacing(space.space_xxs)
        .push(
            widget::button::standard(fl!("pick-folder"))
                .on_press(Message::PickFile(PickTarget::AppImageDir)),
        )
        .push_maybe(config.appimage_dir.is_some().then(|| {
            widget::button::standard(fl!("appimage-dir-reset")).on_press(Message::ResetAppImageDir)
        }));
    let downloads = (!config.skip_update_search).then(|| {
        let dir = config.download_dir.as_deref().or(system_downloads);
        let text = dir.map_or_else(
            || fl!("download-dir-none"),
            |d| fl!("download-dir", path = d.display().to_string()),
        );
        let buttons = widget::row::with_capacity(2)
            .spacing(space.space_xxs)
            .push(
                widget::button::standard(fl!("pick-folder"))
                    .on_press(Message::PickFile(PickTarget::DownloadDir)),
            )
            .push_maybe(config.download_dir.is_some().then(|| {
                widget::button::standard(fl!("appimage-dir-reset"))
                    .on_press(Message::SetDownloadDir(None))
            }));
        widget::column::with_capacity(2)
            .spacing(space.space_xs)
            .push(widget::text::body(text))
            .push(buttons)
    });
    widget::column::with_capacity(12)
        .spacing(space.space_s)
        .push(widget::text::heading(fl!("appimage-dir")))
        .push(widget::text::body(dir))
        .push_maybe(ignored.map(warning))
        .push(buttons)
        .push_maybe(dir_error.map(|e| warning(e.to_owned())))
        .push(
            widget::toggler(config.show_hidden)
                .duration(super::SWITCH_TIME)
                .spacing(8)
                .label(fl!("show-hidden"))
                .on_toggle(Message::SetShowHidden),
        )
        .push(
            widget::toggler(!config.skip_update_search)
                .duration(super::SWITCH_TIME)
                .spacing(8)
                .label(fl!("update-search"))
                .on_toggle(Message::SetUpdateSearch),
        )
        .push_maybe(downloads)
        .push(widget::button::standard(fl!("scan")).on_press(Message::ScanAppImages))
        .push_maybe(found.map(|f: Element<'a, Message>| f))
        .push(widget::button::text(fl!("about")).on_press(Message::ShowAbout))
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
        assert!(!ok("/home", "/home"), "a parent of home");
        assert!(
            !ok("/mnt/link-to-home-parent", "/home"),
            "a symlink to a parent"
        );
        assert!(ok("/home/u2", "/home/u2"), "a sibling with a common prefix");
        assert!(
            !ok("/home/u/new/..", "/home/u/new/.."),
            "not resolvable, has .."
        );
    }
}
