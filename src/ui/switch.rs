// SPDX-License-Identifier: GPL-3.0-or-later
//! The switch of an app row. Looks like the one of libcosmic, which follows the clock: after
//! a late frame its knob jumps to where it should be by now. This one goes on from where it
//! was last seen.

use super::app::Message;
use cosmic::iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer,
    widget::{Tree, tree},
};
use cosmic::iced::time::{Duration, Instant};
use cosmic::iced::widget::toggler::{Catalog, Status};
use cosmic::iced::{Border, Event, Length, Point, Rectangle, Size, Vector, touch, window};
use cosmic::{Element, Renderer, Theme};

/// The knob moves by no more than this per frame. Longer than a frame at 90 Hz; a slower
/// screen shows just as many frames, so the motion takes a little longer there.
const STEP: Duration = Duration::from_millis(12);
const SIZE: Size = Size::new(48., 24.);
const GAP: f32 = 8.;

/// `on_toggle` makes the message for the new state; `None`: the switch is locked.
pub(super) fn view<'a>(
    label: String,
    on: bool,
    on_toggle: Option<impl Fn(bool) -> Message + 'a>,
) -> Element<'a, Message> {
    Element::new(Switch {
        label: cosmic::widget::text(label).into(),
        on,
        on_toggle: on_toggle.map(|f| Box::new(f) as _),
    })
}

struct Switch<'a> {
    label: Element<'a, Message>,
    on: bool,
    on_toggle: Option<Box<dyn Fn(bool) -> Message + 'a>>,
}

struct State {
    /// Where the knob is: 0 is off, 1 is on.
    at: f32,
    /// The last frame of the running motion.
    last: Option<Instant>,
    hovered: bool,
    pressed: bool,
}

impl State {
    /// One frame. `true`: the knob has not arrived yet.
    fn advance(&mut self, on: bool, now: Instant) -> bool {
        let goal = f32::from(u8::from(on));
        if self.at == goal {
            self.last = None;
            return false;
        }
        let last = self.last.replace(now);
        let time = last.map_or(STEP, |l| now.saturating_duration_since(l).min(STEP));
        let way = time.as_secs_f32() / super::SWITCH_TIME.as_secs_f32();
        self.at += (goal - self.at).clamp(-way, way);
        true
    }
}

impl Widget<Message, Theme, Renderer> for Switch<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State {
            at: f32::from(u8::from(self.on)),
            last: None,
            hovered: false,
            pressed: false,
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.label)]
    }
    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.label));
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }
    fn layout(&mut self, tree: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        let room = limits.loose().shrink(Size::new(SIZE.width + GAP, 0.));
        let label = self
            .label
            .as_widget_mut()
            .layout(&mut tree.children[0], r, &room);
        let text = label.size();
        let height = text.height.max(SIZE.height);
        let middle = |h: f32| (height - h) / 2.;
        layout::Node::with_children(
            Size::new(text.width + GAP + SIZE.width, height),
            vec![
                label.move_to(Point::new(0., middle(text.height))),
                layout::Node::new(SIZE).move_to(Point::new(text.width + GAP, middle(SIZE.height))),
            ],
        )
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                if state.advance(self.on, *now) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                state.pressed = cursor.is_over(layout.bounds());
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                if std::mem::take(&mut state.pressed)
                    && cursor.is_over(layout.bounds())
                    && let Some(message) = &self.on_toggle
                {
                    shell.publish(message(!self.on));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let hovered = cursor.is_over(layout.child(1).bounds());
                if std::mem::replace(&mut state.hovered, hovered) != hovered {
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }
    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if self.on_toggle.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let label = layout.child(0);
        self.label.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            label,
            cursor,
            viewport,
        );
        let bounds = layout.child(1).bounds();
        let is_toggled = self.on;
        let look = theme.style(
            &(),
            if self.on_toggle.is_none() {
                Status::Disabled { is_toggled }
            } else if cursor.is_over(bounds) {
                Status::Hovered { is_toggled }
            } else {
                Status::Active { is_toggled }
            },
        );
        let mut fill = |bounds, radius, color| {
            let border = Border {
                radius,
                ..Default::default()
            };
            let quad = renderer::Quad {
                bounds,
                border,
                ..Default::default()
            };
            renderer.fill_quad(quad, color);
        };
        fill(bounds, look.border_radius, look.background);
        let margin = look.handle_margin;
        let knob = bounds.height - 2. * margin;
        let way = bounds.width - 2. * margin - knob;
        let x = cosmic::anim::slerp(0., way, tree.state.downcast_ref::<State>().at);
        let knob = Rectangle::new(
            bounds.position() + Vector::new(margin + x, margin),
            Size::new(knob, knob),
        );
        fill(knob, look.handle_radius, look.foreground);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::list::tests::renderer;
    use cosmic::iced::advanced::{clipboard, renderer::Headless};
    use cosmic::iced::runtime::user_interface::{Cache, UserInterface};

    const WINDOW: Size<u32> = Size::new(200, 40);
    /// On the switch, not on its label.
    const OVER: mouse::Cursor = mouse::Cursor::Available(Point::new(110., 12.));

    fn message(on: bool) -> Message {
        Message::SetShowHidden(on)
    }

    fn ours(on: bool, usable: bool) -> Element<'static, Message> {
        view("Auf Desktop".into(), on, usable.then_some(message))
    }

    fn picture(e: Element<'_, Message>, theme: &Theme, cursor: mouse::Cursor) -> Vec<u8> {
        let mut r = renderer();
        let size = Size::new(WINDOW.width as f32, WINDOW.height as f32);
        let mut ui = UserInterface::build(e, size, Cache::new(), &mut r);
        let color = theme.cosmic().on_bg_color().into();
        let style = renderer::Style {
            icon_color: color,
            text_color: color,
            scale_factor: 1.,
        };
        ui.draw(&mut r, theme, &style, cursor);
        r.screenshot(WINDOW, 1., theme.cosmic().bg_color().into())
    }

    #[test]
    fn looks_like_the_switch_of_libcosmic() {
        for theme in [Theme::dark(), Theme::light()] {
            for on in [false, true] {
                for (usable, cursor) in [
                    (true, mouse::Cursor::Unavailable),
                    (true, OVER),
                    (false, mouse::Cursor::Unavailable),
                ] {
                    let theirs = cosmic::widget::toggler(on)
                        .spacing(8)
                        .label("Auf Desktop".to_owned())
                        .on_toggle_maybe(usable.then_some(message));
                    let ours = picture(ours(on, usable), &theme, cursor);
                    let same = ours == picture(theirs.into(), &theme, cursor);
                    assert!(same, "on {on}, usable {usable}, {cursor:?}");
                    if cursor == OVER {
                        let plain = picture(self::ours(on, usable), &theme, Default::default());
                        assert!(ours != plain, "the mouse is over the switch");
                    }
                }
            }
        }
    }

    /// The frame times of real clicks at 90 Hz, with frames that came late.
    #[test]
    fn a_late_frame_never_makes_the_knob_jump() {
        let even = [11; 40];
        let late = [
            5, 58, 9, 4, 11, 11, 11, 20, 3, 11, 11, 11, 21, 10, 11, 11, 11, 11, 11, 11,
        ];
        let steps = |gaps: &[u64]| {
            let mut state = State {
                at: 0.,
                last: None,
                hovered: false,
                pressed: false,
            };
            let mut now = Instant::now();
            let mut seen = vec![0.];
            for gap in gaps {
                state.advance(true, now);
                seen.push(cosmic::anim::slerp(0., 24., state.at));
                now += Duration::from_millis(*gap);
            }
            assert_eq!(state.at, 1., "arrives");
            assert!(!state.advance(true, now), "and asks for no more frames");
            seen.windows(2).map(|w| w[1] - w[0]).fold(0., f32::max)
        };
        assert!(steps(&late) < steps(&even) * 1.2, "{} px", steps(&late));
    }

    #[test]
    fn turns_around_where_it_is() {
        let mut state = State {
            at: 0.,
            last: None,
            hovered: false,
            pressed: false,
        };
        let start = Instant::now();
        for frame in 0..8 {
            state.advance(true, start + STEP * frame);
        }
        let before = state.at;
        assert!(before > 0.3 && before < 0.7);
        state.advance(false, start + STEP * 8);
        assert!(state.at < before && before - state.at < 0.1);
    }

    #[test]
    fn only_a_whole_click_on_a_usable_switch_counts() {
        let away = mouse::Cursor::Available(Point::new(199., 39.));
        let label = mouse::Cursor::Available(Point::new(10., 12.));
        for (usable, press, release, counts) in [
            (true, OVER, OVER, true),
            (true, label, label, true),
            (false, OVER, OVER, false),
            (true, away, OVER, false),
            (true, OVER, away, false),
        ] {
            let mut r = renderer();
            let size = Size::new(WINDOW.width as f32, WINDOW.height as f32);
            let mut ui = UserInterface::build(ours(false, usable), size, Cache::new(), &mut r);
            let mut sent = Vec::new();
            for (event, cursor) in [
                (mouse::Event::ButtonPressed(mouse::Button::Left), press),
                (mouse::Event::ButtonReleased(mouse::Button::Left), release),
            ] {
                let event = [Event::Mouse(event)];
                let _ = ui.update(&event, cursor, &mut r, &mut clipboard::Null, &mut sent);
            }
            let on = matches!(sent[..], [Message::SetShowHidden(true)]);
            assert_eq!(on, counts, "{usable} {press:?} {release:?}");
        }
    }
}
