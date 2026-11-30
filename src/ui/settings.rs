// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings drawer: AppImage folder, hidden apps, opt-in folder scan.

use super::app::Message;
use super::config::Config;
use super::new_dialog::PickTarget;
use crate::fl;
use cosmic::prelude::*;
use cosmic::widget;
use std::path::{Path, PathBuf};

/// The configured AppImage folder, or `~/Applications`.
pub fn appimage_dir(configured: Option<&Path>, home: &Path) -> PathBuf {
    configured.map_or_else(|| home.join("Applications"), Path::to_path_buf)
}

/// `scan` is `None` until the user ran a scan.
pub fn view<'a>(config: &'a Config, scan: Option<&'a [PathBuf]>) -> Element<'a, Message> {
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
                        .on_press(Message::Integrate(p.clone())),
                ))
            })
            .into()
    });
    widget::column::with_capacity(6)
        .spacing(space.space_s)
        .push(widget::text::heading(fl!("appimage-dir")))
        .push(widget::text::body(dir))
        .push(
            widget::button::standard(fl!("pick-folder"))
                .on_press(Message::PickFile(PickTarget::AppImageDir)),
        )
        .push(
            widget::toggler(config.show_hidden)
                .label(fl!("show-hidden"))
                .on_toggle(Message::SetShowHidden),
        )
        .push(widget::button::standard(fl!("scan")).on_press(Message::ScanAppImages))
        .push_maybe(found.map(|f: Element<'a, Message>| f))
        .into()
}
