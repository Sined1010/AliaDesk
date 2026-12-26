// SPDX-License-Identifier: GPL-3.0-or-later
//! The question before an AppImage is switched to a new version: keep or delete the old file.

use super::app::Message;
use super::new_dialog::Draft;
use crate::core::appimage::OldFile;
use crate::fl;
use cosmic::prelude::*;
use cosmic::widget;

pub fn view(d: &Draft, busy: bool) -> Element<'_, Message> {
    let Some(r) = &d.replace else {
        return widget::Space::new().into();
    };
    let new = d.file.as_deref().map(|p| p.display().to_string());
    let deletable = r.probe.is_some_and(|p| p.old_deletable);
    // locked until it is known where the new file goes
    let ready = !busy && r.probe.is_some();
    let answer = |o: OldFile| ready.then_some(Message::ReplaceOld(o));
    let mut body = widget::column::with_capacity(4)
        .spacing(cosmic::theme::spacing().space_xs)
        .push(widget::text::body(fl!(
            "replace-old",
            path = r.old.display().to_string()
        )))
        .push(widget::text::body(fl!(
            "replace-new",
            path = new.unwrap_or_default()
        )))
        .push(widget::text::body(fl!("replace-unchecked")));
    if deletable {
        body = body.push(widget::text::body(fl!("replace-question")));
    }
    let dialog = widget::dialog()
        .title(fl!("replace-title", name = d.name.as_str()))
        .control(body)
        .primary_action(
            widget::button::suggested(if deletable {
                fl!("replace-keep")
            } else {
                fl!("replace-confirm")
            })
            .on_press_maybe(answer(OldFile::Keep)),
        )
        .secondary_action(widget::button::standard(fl!("cancel")).on_press(Message::CancelReplace));
    if deletable {
        dialog.tertiary_action(
            widget::button::destructive(fl!("replace-delete"))
                .on_press_maybe(answer(OldFile::Delete)),
        )
    } else {
        dialog
    }
    .into()
}
