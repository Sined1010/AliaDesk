// SPDX-License-Identifier: GPL-3.0-or-later
//! The question before an AppImage is switched to a new version: keep or delete the old file.

use super::app::Message;
use super::new_dialog::Draft;
use crate::core::appimage::{OldFile, Placement};
use crate::fl;
use cosmic::prelude::*;
use cosmic::widget;

pub fn view(d: &Draft, busy: bool) -> Element<'_, Message> {
    let Some(r) = &d.replace else {
        return widget::Space::new().into();
    };
    let new = d.file.as_deref().map(|p| p.display().to_string());
    let deletable = d.can_delete_old();
    // the form shows both, the question from the list has to say it
    let effect = r.probe.filter(|_| r.quick).map(|_| match d.placement {
        Placement::InPlace => fl!("replace-makes-executable"),
        _ => fl!("replace-moves"),
    });
    // locked until it is known where the new file goes
    let ready = !busy && r.probe.is_some();
    let answer = |o: OldFile| ready.then_some(Message::ReplaceOld(o));
    let mut body = widget::column::with_capacity(5)
        .spacing(cosmic::theme::spacing().space_xs)
        .push(widget::text::body(fl!(
            "replace-old",
            path = r.old.display().to_string()
        )))
        .push(widget::text::body(fl!(
            "replace-new",
            path = new.unwrap_or_default()
        )))
        .push_maybe(effect.map(widget::text::body))
        .push(widget::text::body(fl!("replace-unchecked")));
    if r.running {
        body = body.push(widget::text::body(fl!("replace-running")));
    } else if deletable {
        body = body.push(widget::text::body(fl!("replace-question")));
    } else if r.probe.is_some_and(|p| p.old_stays) {
        body = body.push(widget::text::body(fl!("replace-stays")));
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
        .secondary_action(
            widget::button::standard(fl!("cancel"))
                .on_press_maybe((!r.running).then_some(Message::CancelReplace)),
        );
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
