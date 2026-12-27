// SPDX-License-Identifier: GPL-3.0-or-later
//! Smooth mouse-wheel lines at redraw time. Pixel deltas already come from
//! continuous input devices and go straight to the native scrollable.
use super::app::Message;
use cosmic::iced::advanced::{
    Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
    widget::{Operation, Tree, tree},
};
use cosmic::iced::{Event, Length, Rectangle, Size, Vector, time::Instant, window};
use cosmic::{Element, Renderer, Theme};

pub(super) fn smooth(content: Element<'_, Message>, switch_pending: bool) -> Element<'_, Message> {
    Element::new(Wheel {
        content,
        switch_pending,
    })
}

struct Wheel<'a> {
    content: Element<'a, Message>,
    switch_pending: bool,
}

#[derive(Default)]
struct Motion {
    remaining: f32,
    shift: bool,
    last: Option<Instant>,
    rows_rebuilt: bool,
}

fn step(remaining: f32, seconds: f32) -> f32 {
    // Exponential decay, independent of the display refresh rate.
    let rest = remaining * (-seconds / 0.025).exp();
    if rest.abs() < 0.8 {
        remaining
    } else {
        remaining - rest
    }
}

impl Motion {
    fn push(&mut self, lines: f32, now: Instant) -> f32 {
        if self.remaining == 0. || self.remaining.signum() != lines.signum() {
            self.remaining = 0.;
            self.last = Some(now);
        }
        // Apply a fifth immediately, then ease out the rest without queuing stale input.
        let pixels = lines * 60.;
        let direct = pixels * 0.2;
        self.remaining = (self.remaining + pixels - direct).clamp(-240., 240.);
        direct
    }
    fn tick(&mut self, now: Instant) -> f32 {
        let last = self.last.replace(now).unwrap_or(now);
        let delta = step(
            self.remaining,
            now.saturating_duration_since(last).as_secs_f32(),
        );
        self.remaining -= delta;
        delta
    }
}

impl Widget<Message, Theme, Renderer> for Wheel<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Motion>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Motion::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&mut self, t: &mut Tree) {
        t.diff_children(std::slice::from_mut(&mut self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, l: &layout::Limits) -> layout::Node {
        // not in `diff`: an opening tooltip also makes the list lose its rows
        t.state.downcast_mut::<Motion>().rows_rebuilt = true;
        self.content
            .as_widget_mut()
            .layout(&mut t.children[0], r, l)
    }
    fn update(
        &mut self,
        t: &mut Tree,
        event: &Event,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        r: &Renderer,
        c: &mut dyn Clipboard,
        s: &mut Shell<'_, Message>,
        v: &Rectangle,
    ) {
        let motion = t.state.downcast_mut::<Motion>();
        let child = self.content.as_widget_mut();
        let tree = &mut t.children[0];
        // After a new layout iced List only creates its rows on the first redraw. Hand it on
        // twice, or a moving switch stands still for a frame after every message.
        if matches!(event, Event::Window(window::Event::RedrawRequested(_)))
            && std::mem::take(&mut motion.rows_rebuilt)
        {
            child.update(tree, event, l, cursor, r, c, s, v);
        }
        match event {
            Event::Keyboard(cosmic::iced::keyboard::Event::ModifiersChanged(keys)) => {
                motion.shift = keys.shift();
                motion.remaining = 0.;
            }
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { y, .. },
            }) if !motion.shift && *y != 0. && cursor.is_over(l.bounds()) => {
                let y = motion.push(*y, Instant::now());
                let wheel = Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Pixels { x: 0., y },
                });
                child.update(tree, &wheel, l, cursor, r, c, s, v);
                if !s.is_event_captured() {
                    motion.remaining = 0.;
                    return;
                }

                s.request_redraw();
                return;
            }
            Event::Window(window::Event::RedrawRequested(now))
                if motion.remaining != 0. && cursor.is_over(l.bounds()) =>
            {
                let y = motion.tick(*now);
                if y != 0. {
                    let wheel = Event::Mouse(mouse::Event::WheelScrolled {
                        delta: mouse::ScrollDelta::Pixels { x: 0., y },
                    });
                    let mut messages = Vec::new();
                    let mut local = Shell::new(&mut messages);
                    child.update(tree, &wheel, l, cursor, r, c, &mut local, v);
                    if !local.is_event_captured() {
                        motion.remaining = 0.;
                    }
                    for message in messages {
                        s.publish(message);
                    }
                }
                if motion.remaining != 0. {
                    s.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. })
            | Event::Keyboard(_)
            | Event::Window(window::Event::Unfocused) => motion.remaining = 0.,
            _ if !cursor.is_over(l.bounds()) => motion.remaining = 0.,
            _ => {}
        }
        // The switches look usable while a desktop change is in flight, but ignore a
        // second click until it is done.
        let cursor = match event {
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(cosmic::iced::touch::Event::FingerLifted { .. })
                if self.switch_pending =>
            {
                mouse::Cursor::Unavailable
            }
            _ => cursor,
        };
        child.update(tree, event, l, cursor, r, c, s, v);
    }
    fn draw(
        &self,
        t: &Tree,
        r: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        v: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(&t.children[0], r, theme, style, l, cursor, v)
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        self.content
            .as_widget_mut()
            .operate(&mut t.children[0], l, r, op)
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        v: &Rectangle,
        r: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(&t.children[0], l, cursor, v, r)
    }
    fn overlay<'b>(
        &'b mut self,
        t: &'b mut Tree,
        l: Layout<'b>,
        r: &Renderer,
        v: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(&mut t.children[0], l, r, v, translation)
    }
    fn a11y_nodes(
        &self,
        l: Layout<'_>,
        t: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        self.content
            .as_widget()
            .a11y_nodes(l, &t.children[0], cursor)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn responds_immediately_and_settles_within_110_ms() {
        let mut motion = Motion::default();
        let now = Instant::now();
        let direct = motion.push(1., now);
        assert_eq!(direct + motion.remaining, 60.);
        assert!((1.0..60.0).contains(&motion.remaining));
        motion.tick(now + std::time::Duration::from_millis(110));
        assert_eq!(motion.remaining, 0.);
    }
    #[test]
    fn direction_change_cancels_the_old_motion() {
        let mut motion = Motion::default();
        let start = Instant::now();
        motion.push(1., start);
        let next = start + std::time::Duration::from_millis(16);
        assert!(motion.tick(next) > 0.);
        let direct = motion.push(-1., next);
        assert_eq!(direct + motion.remaining, -60.);
    }
    #[test]
    fn one_notch_takes_multiple_frames_without_losing_distance() {
        for (hz, frames) in [(60., 7), (144., 15)] {
            let mut motion = Motion::default();
            let start = Instant::now();
            let mut distance = motion.push(-1., start);
            assert_eq!(distance, -12.);
            for frame in 1..=frames {
                let now = start + std::time::Duration::from_secs_f32(frame as f32 / hz);
                let delta = motion.tick(now);
                assert!(delta < 0.);
                distance += delta;
            }
            assert!((distance + 60.).abs() < 0.001);
            assert_eq!(motion.remaining, 0.);
            assert_eq!(motion.tick(start + std::time::Duration::from_secs(1)), 0.);
        }
    }
}
