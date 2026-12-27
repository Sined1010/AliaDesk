// SPDX-License-Identifier: GPL-3.0-or-later
//! Removing own entries: a plain confirmation, or the graded AppImage dialog.

use super::app::Message;
use super::list::{Problem, Row};
use crate::core::appimage::RemoveScope;
use crate::fl;
use cosmic::prelude::*;
use cosmic::widget;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum Manage {
    /// Not an AppImage: removes the row's carried entries.
    Remove(Box<Row>),
    /// AppImage with its file (`exec_target`): choose (a) menu only or (b) everything.
    AppImage(Box<Row>, PathBuf),
    /// (b) chosen: confirm with the exact file path.
    Everything(PathBuf),
}

pub fn view(m: &Manage, busy: bool) -> Element<'_, Message> {
    let cancel = widget::button::standard(fl!("cancel")).on_press(Message::CloseDialog);
    let confirm = |label: String| {
        widget::button::destructive(label).on_press_maybe((!busy).then_some(Message::ConfirmRemove))
    };
    // a drive that is not connected looks the same as a deleted target
    let hint = |row: &Row, body: String| match &row.problem {
        Some(Problem::MissingTarget(_)) => format!("{body}\n\n{}", fl!("remove-missing-target")),
        Some(Problem::NotInstalled) => format!("{body}\n\n{}", fl!("remove-not-installed")),
        Some(Problem::Outdated) | None => body,
    };
    match m {
        Manage::Remove(row) => widget::dialog()
            .title(fl!("remove-title", name = row.app.name.as_str()))
            .body(hint(row, fl!("remove-body")))
            .primary_action(confirm(fl!("remove")))
            .secondary_action(cancel),
        Manage::AppImage(row, path) => {
            let d = widget::dialog()
                .title(fl!("remove-title", name = row.app.name.as_str()))
                .body(hint(
                    row,
                    fl!("remove-appimage-body", path = path.display().to_string()),
                ))
                .primary_action(
                    widget::button::destructive(fl!("remove-everything"))
                        .on_press(Message::RemoveAppImage(RemoveScope::Everything)),
                )
                .secondary_action(cancel);
            // (a) does nothing for a desktop-only entry, so it is offered only with a menu entry
            match row.menu {
                Some(_) => d.tertiary_action(
                    widget::button::standard(fl!("remove-menu-only")).on_press_maybe(
                        (!busy).then_some(Message::RemoveAppImage(RemoveScope::MenuOnly)),
                    ),
                ),
                None => d,
            }
        }
        Manage::Everything(path) => widget::dialog()
            .title(fl!("remove-everything-title"))
            .body(fl!(
                "remove-everything-body",
                path = path.display().to_string()
            ))
            .primary_action(confirm(fl!("remove-everything")))
            .secondary_action(cancel),
    }
    .into()
}
