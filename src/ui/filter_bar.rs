// SPDX-License-Identifier: GPL-3.0-or-later
//! One fixed slot per filter. Move only its icon and fade in the label.
use super::app::Message;
use crate::core::filter::Filter;
use cosmic::{
    Element, Renderer, Theme,
    iced::{
        Color, Event, Length, Point, Rectangle, Size,
        advanced::{
            Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer,
            svg::{self, Renderer as _},
            text::{self, Renderer as _},
            widget::{Id, Operation, Tree, operation::Focusable, tree},
        },
        alignment, keyboard,
        time::{Duration, Instant},
        touch, window,
    },
    theme::SegmentedButton,
    widget::{
        self,
        segmented_button::{SingleSelectModel, StyleSheet},
    },
};
use iced_accessibility::{
    A11yTree,
    accesskit::{Action, Node, Rect, Role, Toggled},
};

const FADE: Duration = Duration::from_millis(150);
const COUNT: usize = Filter::ALL.len();

pub(super) fn view(model: &SingleSelectModel) -> Element<'_, Message> {
    Element::new(Bar(model))
}

struct Bar<'a>(&'a SingleSelectModel);

fn themed(name: &'static str, fallback: &'static [u8]) -> svg::Handle {
    // On Linux a missing named icon can still yield a handle with an empty SVG.
    widget::icon::from_name(name)
        .size(16)
        .path()
        .filter(|path| path.extension().is_some_and(|ext| ext == "svg") && path.is_file())
        .map(svg::Handle::from_path)
        .unwrap_or_else(|| svg::Handle::from_memory(fallback))
}

fn icon(filter: Filter) -> svg::Handle {
    match filter {
        Filter::All => themed(
            "view-grid-symbolic",
            include_bytes!("../../resources/filters/view-grid-symbolic.svg"),
        ),
        Filter::OnDesktop => themed(
            "video-display-symbolic",
            include_bytes!("../../resources/filters/video-display-symbolic.svg"),
        ),
        Filter::System => themed(
            "preferences-system-symbolic",
            include_bytes!("../../resources/filters/preferences-system-symbolic.svg"),
        ),
        Filter::Own => themed(
            "user-info-symbolic",
            include_bytes!("../../resources/filters/user-info-symbolic.svg"),
        ),
        Filter::Flatpak => svg::Handle::from_memory(
            include_bytes!("../../resources/filters/flatpak.svg").as_slice(),
        ),
        Filter::Snap => svg::Handle::from_memory(
            include_bytes!("../../resources/filters/snapcraft.svg").as_slice(),
        ),
        Filter::AppImage => svg::Handle::from_memory(
            include_bytes!("../../resources/filters/appimage.svg").as_slice(),
        ),
    }
}

struct Fade {
    amount: f32,
    start: Option<(Instant, f32)>,
    selected: bool,
}

impl Fade {
    fn new(selected: bool) -> Self {
        Self {
            amount: u8::from(selected) as f32,
            start: None,
            selected,
        }
    }

    fn advance(&mut self, selected: bool, now: Instant) -> bool {
        if self.selected != selected {
            self.start = Some((now, self.amount));
            self.selected = selected;
        }
        let Some((start, from)) = self.start else {
            return false;
        };
        let t = now.saturating_duration_since(start).as_secs_f32() / FADE.as_secs_f32();
        let target = u8::from(selected) as f32;
        if t >= 1. || from == target {
            *self = Self::new(selected);
            return false;
        }
        self.amount = target + (from - target) * (1. - t).powi(3);
        true
    }
}

struct Slot {
    id: Id,
    icon: svg::Handle,
    label: text::paragraph::Plain<<Renderer as text::Renderer>::Paragraph>,
    fade: Fade,
}

struct State {
    slots: Vec<Slot>,
    focused: bool,
    keyboard_focus: bool,
    pressed: Option<usize>,
    hover: Option<usize>,
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
        self.keyboard_focus = true;
    }
    fn unfocus(&mut self) {
        self.focused = false;
    }
}

fn cell(bounds: Rectangle, index: usize) -> Rectangle {
    let width = bounds.width / COUNT as f32;
    Rectangle {
        x: bounds.x + index as f32 * width,
        width,
        ..bounds
    }
}

fn hit(bounds: Rectangle, point: Point) -> Option<usize> {
    bounds
        .contains(point)
        .then(|| (((point.x - bounds.x) / bounds.width * COUNT as f32) as usize).min(COUNT - 1))
}

fn navigate(index: usize, key: keyboard::key::Named) -> Option<usize> {
    use keyboard::key::Named;
    match key {
        Named::ArrowLeft => Some((index + COUNT - 1) % COUNT),
        Named::ArrowRight => Some((index + 1) % COUNT),
        Named::Home => Some(0),
        Named::End => Some(COUNT - 1),
        _ => None,
    }
}

impl Bar<'_> {
    fn selected(&self) -> usize {
        self.0
            .iter()
            .position(|id| self.0.is_active(id))
            .unwrap_or_default()
    }
}

impl Widget<Message, Theme, Renderer> for Bar<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State {
            slots: self
                .0
                .iter()
                .map(|key| Slot {
                    id: Id::unique(),
                    icon: icon(self.0.data::<Filter>(key).copied().unwrap_or_default()),
                    label: Default::default(),
                    fade: Fade::new(self.0.is_active(key)),
                })
                .collect(),
            focused: false,
            keyboard_focus: false,
            pressed: None,
            hover: None,
        })
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }
    fn layout(&mut self, tree: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let w = limits.max().width / COUNT as f32;
        let (height, size) = if w >= 118. {
            (40., 14.)
        } else if w >= 80. {
            (44., 12.)
        } else {
            (54., (w / 5.).clamp(9., 12.))
        };
        let state = tree.state.downcast_mut::<State>();
        for (slot, key) in state.slots.iter_mut().zip(self.0.iter()) {
            let label = self.0.text(key).unwrap_or_default();
            let short;
            let content = if w < 80. {
                short = label.replace(' ', "\n").replace("AppImage", "App\nImage");
                &short
            } else {
                label
            };
            slot.label.update(text::Text {
                content,
                bounds: Size::INFINITE,
                size: size.into(),
                font: cosmic::font::semibold(),
                line_height: 1.15.into(),
                align_x: text::Alignment::Center,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
                ellipsize: Default::default(),
            });
        }
        layout::Node::new(limits.resolve(Length::Fill, Length::Fixed(height), Size::ZERO))
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _: &Renderer,
        op: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let id = state.slots[self.selected()].id.clone();
        op.focusable(Some(&id), layout.bounds(), state);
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
        let bounds = layout.bounds();
        let slot = || cursor.position().and_then(|p| hit(bounds, p));
        let next = match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                for (item, key) in state.slots.iter_mut().zip(self.0.iter()) {
                    if item.fade.advance(self.0.is_active(key), *now) {
                        shell.request_redraw();
                    }
                }
                return;
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let hover = hit(bounds, *position);
                if state.hover != hover {
                    state.hover = hover;
                    shell.request_redraw();
                }
                return;
            }
            Event::Mouse(mouse::Event::CursorLeft)
            | Event::Touch(touch::Event::FingerLost { .. })
            | Event::Window(window::Event::Unfocused) => {
                state.hover = None;
                state.pressed = None;
                shell.request_redraw();
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                state.pressed =
                    if let Event::Touch(touch::Event::FingerPressed { position, .. }) = event {
                        hit(bounds, *position)
                    } else {
                        slot()
                    };
                state.focused = state.pressed.is_some();
                state.keyboard_focus = false;
                shell.request_redraw();
                if state.focused {
                    shell.capture_event();
                }
                return;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                let Some(pressed) = state.pressed.take() else {
                    return;
                };
                let end = if let Event::Touch(touch::Event::FingerLifted { position, .. }) = event {
                    hit(bounds, *position)
                } else {
                    slot()
                };
                shell.request_redraw();
                shell.capture_event();
                end.filter(|&i| i == pressed)
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key),
                modifiers,
                ..
            }) if state.focused && modifiers.is_empty() => {
                let next = navigate(self.selected(), *key);
                if next.is_some() {
                    state.keyboard_focus = true;
                    shell.request_redraw();
                }
                next
            }
            Event::A11y(id, request) if request.action == Action::Click => {
                state.slots.iter().position(|s| s.id == *id)
            }
            _ => None,
        };
        if let Some(i) = next
            && let Some(key) = self.0.iter().nth(i)
        {
            // also for the active one: it leads back from the list of notices
            shell.publish(Message::SetFilter(key));
            shell.capture_event();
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
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn a11y_nodes(&self, layout: Layout<'_>, tree: &Tree, _: mouse::Cursor) -> A11yTree {
        let state = tree.state.downcast_ref::<State>();
        A11yTree::join(
            state
                .slots
                .iter()
                .zip(self.0.iter())
                .enumerate()
                .map(|(i, (slot, key))| {
                    let b = cell(layout.bounds(), i);
                    let mut node = Node::new(Role::RadioButton);
                    node.add_action(Action::Click);
                    node.set_label(self.0.text(key).unwrap_or_default());
                    node.set_toggled(Toggled::from(self.0.is_active(key)));
                    node.set_bounds(Rect::new(
                        b.x.into(),
                        b.y.into(),
                        (b.x + b.width).into(),
                        (b.y + b.height).into(),
                    ));
                    A11yTree::leaf(node, slot.id.clone())
                }),
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let style = theme.horizontal(&SegmentedButton::Control);
        if let Some(bg) = style.background {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: style.border,
                    ..Default::default()
                },
                bg,
            );
        }
        let divider: Color = theme.current_container().component.divider.into();
        let accent = style.active.text_color;
        for (i, slot) in state.slots.iter().enumerate() {
            let b = cell(bounds, i);
            let (x, y) = (b.center_x(), b.center_y());
            let alpha = slot.fade.amount;
            let mut border = match i {
                0 => style.active.first.border,
                i if i == COUNT - 1 => style.active.last.border,
                _ => style.active.middle.border,
            };
            let bg = if state.pressed == Some(i) {
                style.pressed.background
            } else if cursor.is_over(b) {
                style.hover.background
            } else {
                style.active.background.map(|c| c.scale_alpha(alpha))
            };
            if state.focused && state.keyboard_focus && slot.fade.selected {
                border.color = accent;
                border.width = 1.;
            }
            if let Some(bg) = bg {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: b,
                        border,
                        ..Default::default()
                    },
                    bg,
                );
            }
            if i > 0 {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle { width: 1., ..b },
                        ..Default::default()
                    },
                    divider,
                );
            }
            // Use one icon throughout the transition. Make room before showing text.
            let shift = (alpha * 1.5).min(1.);
            let width = slot.label.min_width();
            let height = slot.label.min_height();
            let (dx, dy, label) = if b.width >= 118. {
                (
                    -(width + 6.) / 2.,
                    0.,
                    Point::new(x + 13. - width / 2., y - height / 2.),
                )
            } else {
                (
                    0.,
                    -(height + 2.) / 2.,
                    Point::new(x - width / 2., y + 11. - height / 2.),
                )
            };
            let area = Rectangle {
                x: x - 10. + dx * shift,
                y: y - 10. + dy * shift,
                width: 20.,
                height: 20.,
            };
            let tint = if slot.fade.selected {
                accent
            } else {
                style.inactive.text_color
            };
            renderer.draw_svg(svg::Svg::new(slot.icon.clone()).color(tint), area, b);
            let opacity = alpha * 3. - 2.;
            if opacity > 0. {
                renderer.fill_paragraph(slot.label.raw(), label, accent.scale_alpha(opacity), b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_system_icon_uses_the_bundled_svg() {
        let fallback = include_bytes!("../../resources/filters/view-grid-symbolic.svg");
        assert_eq!(
            themed("aliadesk-test-missing-icon-symbolic", fallback),
            svg::Handle::from_memory(fallback.as_slice())
        );
    }

    #[test]
    fn saved_filter_starts_in_place_and_fast_switches_finish() {
        let start = Instant::now();
        let mut fade = Fade::new(true);
        assert!(!fade.advance(true, start));
        assert_eq!(fade.amount, 1.);
        assert!(fade.advance(false, start));
        let mid = start + FADE / 2;
        assert!(fade.advance(false, mid));
        let amount = fade.amount;
        assert!(amount > 0. && amount < 1.);
        assert!(fade.advance(true, mid));
        assert_eq!(fade.amount, amount);
        assert!(!fade.advance(true, mid + FADE));
        assert_eq!(fade.amount, 1.);
        assert!(!fade.advance(true, mid + FADE * 2));
    }

    #[test]
    fn all_seven_slots_are_equal_and_clickable_up_to_the_edges() {
        for width in [328., 948.] {
            let b = Rectangle {
                x: 16.,
                y: 62.,
                width,
                height: 40.,
            };
            assert_eq!(hit(b, Point::new(15., 70.)), None);
            assert_eq!(hit(b, Point::new(16. + width, 70.)), None);
            for i in 0..COUNT {
                let c = cell(b, i);
                assert_eq!(c.width, width / 7.);
                for x in [c.x + 0.01, c.x + c.width - 0.01] {
                    assert_eq!(hit(b, Point::new(x, 70.)), Some(i));
                }
            }
        }
    }

    /// The list may show only the rows with a notice; the active filter is the way back.
    #[test]
    fn a_click_on_the_active_filter_is_reported() {
        let mut model = SingleSelectModel::default();
        for f in Filter::ALL {
            model.insert().text(f.key()).data(f);
        }
        model.activate_position(0);
        let all = model.active();
        let mut bar = Bar(&model);
        let mut tree = Tree::new(&bar as &dyn Widget<Message, Theme, Renderer>);
        let node = layout::Node::new(Size::new(700., 40.));
        let renderer = super::super::list::tests::renderer();
        let mut messages = Vec::new();
        for event in [
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ] {
            bar.update(
                &mut tree,
                &Event::Mouse(event),
                Layout::new(&node),
                mouse::Cursor::Available(Point::new(20., 20.)),
                &renderer,
                &mut cosmic::iced::advanced::clipboard::Null,
                &mut Shell::new(&mut messages),
                &Rectangle::with_size(Size::new(700., 40.)),
            );
        }
        assert!(matches!(messages[..], [Message::SetFilter(id)] if id == all));
    }

    #[test]
    fn keyboard_wraps_and_jumps_to_first_and_last() {
        use keyboard::key::Named::*;
        assert_eq!(navigate(0, ArrowLeft), Some(6));
        assert_eq!(navigate(6, ArrowRight), Some(0));
        assert_eq!(navigate(3, Home), Some(0));
        assert_eq!(navigate(3, End), Some(6));
        assert_eq!(navigate(3, Enter), None);
    }
}
