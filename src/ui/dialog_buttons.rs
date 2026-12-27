// SPDX-License-Identifier: GPL-3.0-or-later
//! A dialog with three buttons: in one line if they fit, else one below the other.
//! libcosmic cuts them off, up to a button that cannot be seen at all.

use super::app::Message;
use cosmic::Renderer;
use cosmic::iced::advanced::text::{self, Paragraph as _};
use cosmic::iced::{Alignment, Length, Size, alignment, widget::responsive};
use cosmic::prelude::*;
use cosmic::widget::{self, Dialog, TextButton};

/// Label, kind and message; `None`: the button is locked.
pub type Item<'a> = (
    String,
    fn(String) -> TextButton<'a, Message>,
    Option<Message>,
);

/// `items` from left to right: the one set apart, cancel, the suggested one.
pub fn view<'a>(
    dialog: impl Fn() -> Dialog<'a, Message> + 'a,
    items: [Item<'a>; 3],
) -> Element<'a, Message> {
    responsive(move |window| {
        let space = cosmic::theme::spacing();
        // the width of a libcosmic dialog without its margins
        let room = window.width.min(570.) - 2. * f32::from(space.space_m);
        let labels: f32 = items.iter().map(|i| label_width(&i.0)).sum();
        // margins in the three buttons, gaps around them and the space in the middle
        let needed = labels + f32::from(6 * space.space_s + 3 * space.space_xxs);
        let [left, cancel, main] = items
            .clone()
            .map(|(label, kind, message)| kind(label).on_press_maybe(message));
        if needed <= room {
            return dialog()
                .tertiary_action(left)
                .secondary_action(cancel)
                .primary_action(main)
                .into();
        }
        let column = widget::column::with_capacity(3)
            .push(left)
            .push(cancel)
            .push(main)
            .spacing(space.space_xxs)
            .align_x(Alignment::End);
        dialog().primary_action(column).into()
    })
    .width(Length::Shrink)
    .height(Length::Shrink)
    .into()
}

/// As wide as libcosmic draws it on a button.
fn label_width(label: &str) -> f32 {
    <Renderer as text::Renderer>::Paragraph::with_text(text::Text {
        content: label,
        bounds: Size::INFINITE,
        size: 14.into(),
        font: cosmic::font::default(),
        line_height: Default::default(),
        align_x: text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
        ellipsize: Default::default(),
    })
    .min_width()
    .ceil()
}

#[cfg(test)]
mod tests {
    use super::{Item, view};
    use crate::core::appimage::{Placement, Placing, ReplaceProbe};
    use crate::core::entry::{AppEntry, Format, Kind, NewEntry};
    use crate::core::integration::{Location, Managed};
    use crate::ui::app::Message;
    use crate::ui::list::{Row, tests::renderer};
    use crate::ui::manage_dialog::{self, Manage};
    use crate::ui::new_dialog::{Draft, PickTarget};
    use crate::ui::update_dialog;
    use cosmic::iced::advanced::{layout, widget::Tree};
    use cosmic::iced::{Rectangle, Size, Vector};
    use cosmic::prelude::*;
    use cosmic::widget;

    /// The buttons of a dialog in a window of this width, from its last line.
    fn buttons(mut e: Element<'_, Message>, width: f32) -> Vec<Rectangle> {
        fn leaves(n: &layout::Node, at: Vector, out: &mut Vec<Rectangle>) {
            let b = n.bounds() + at;
            // a button is as high as the theme says and holds one thing, its label row
            if b.height == f32::from(cosmic::theme::spacing().space_l) && n.children().len() == 1 {
                out.push(b);
                return;
            }
            for c in n.children() {
                leaves(c, Vector::new(b.x, b.y), out);
            }
        }
        let mut tree = Tree::new(&e);
        let limits = layout::Limits::new(Size::ZERO, Size::new(width, 900.));
        let node = e.as_widget_mut().layout(&mut tree, &renderer(), &limits);
        // responsive, dialog, column, button line
        let last = node.children()[0].children()[0]
            .children()
            .last()
            .unwrap()
            .clone();
        let mut out = Vec::new();
        leaves(&last, Vector::ZERO, &mut out);
        out
    }

    #[test]
    fn no_button_is_cut_off_in_a_narrow_window() {
        let own = Managed {
            path: "/h/a.desktop".into(),
            location: Location::Menu,
            name: "a".into(),
            icon: None,
            source: None,
            appimage: true,
            exec_target: Some("/h/a-1.AppImage".into()),
        };
        let row = Row {
            app: AppEntry {
                id: "a".into(),
                name: "a".into(),
                comment: None,
                icon: None,
                format: Format::AppImage,
                hidden: false,
                path: "/h/a.desktop".into(),
            },
            icon: String::new(),
            handle: Default::default(),
            own: true,
            update: None,
            problem: None,
            menu: Some(own),
            desktop: None,
        };
        let remove = Manage::AppImage(Box::new(row), "/h/a-1.AppImage".into());
        let entry = NewEntry {
            kind: Kind::AppImage("/h/a-1.AppImage".into()),
            name: "a".into(),
            comment: None,
            icon: None,
            categories: vec![],
            terminal: false,
            workdir: None,
        };
        let mut update = Draft::edit(entry, vec![]);
        update.set_path(PickTarget::NewVersion, "/h/a-2.AppImage".into());
        let probe = ReplaceProbe {
            placing: Placing {
                fixed: false,
                default: Placement::Move,
            },
            old_deletable: true,
            old_stays: false,
            over_old: false,
        };
        update.set_probe(std::path::Path::new("/h/a-2.AppImage"), probe);
        // the longest ones; switching the language would disturb other tests
        let german = || {
            let item = |label: &str| -> Item {
                (
                    label.into(),
                    widget::button::standard,
                    Some(Message::Submit),
                )
            };
            view(
                || widget::dialog().title("a"),
                [
                    "Nur App-Menü-Eintrag entfernen",
                    "Abbrechen",
                    "Alles entfernen",
                ]
                .map(item),
            )
        };
        for (name, view) in [
            ("german", &german as &dyn Fn() -> _),
            ("remove", &|| manage_dialog::view(&remove, false)),
            ("update", &|| update_dialog::view(&update, false)),
        ] {
            let wide = buttons(view(), 900.);
            assert_eq!(wide.len(), 3, "{name}");
            // the German labels need two lines in a wide font, as on a system without Open Sans
            let one_line = wide.iter().all(|b| b.y == wide[0].y);
            assert!(one_line || name == "german", "{name}: one line");
            for width in (360..=620).step_by(10) {
                let now = buttons(view(), width as f32);
                assert_eq!(now.len(), 3, "{name} at {width}");
                for (a, b) in now.iter().zip(&wide) {
                    assert_eq!(a.width, b.width, "{name} at {width}: cut off");
                    assert!(
                        a.x >= 0. && a.x + a.width <= width as f32,
                        "{name} at {width}"
                    );
                }
            }
            if name == "update" {
                continue; // short enough in English for one line
            }
            let narrow = buttons(view(), 360.);
            assert!(
                narrow.windows(2).all(|p| p[0].y + p[0].height <= p[1].y),
                "{name}: one below the other"
            );
        }
    }

    /// Large spacing or a long translation: too much even for the widest dialog.
    #[test]
    fn labels_too_long_for_one_line_stack_in_a_wide_window() {
        let item = ("x".repeat(30), widget::button::standard as _, None);
        let dialog = view(
            || widget::dialog().title("a"),
            [item.clone(), item.clone(), item],
        );
        let found = buttons(dialog, 900.);
        assert_eq!(found.len(), 3);
        assert!(found.windows(2).all(|p| p[0].y + p[0].height <= p[1].y));
    }
}
