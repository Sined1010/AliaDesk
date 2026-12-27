// SPDX-License-Identifier: GPL-3.0-or-later
//! Row model of the app list and the view of one row.

use super::app::Message;
use crate::core::entry::{AppEntry, Format};
use crate::core::integration::{Location, Managed};
use crate::core::updates::Found;
use crate::fl;
use cosmic::iced::{Alignment, Length, advanced::text::Wrapping};
use cosmic::prelude::*;
use cosmic::widget;
use std::{collections::HashSet, path::PathBuf};

/// What is wrong with the launcher of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    MissingTarget(PathBuf),
    /// A desktop copy whose app is gone.
    NotInstalled,
    /// A desktop copy that starts its app the way it was before a change.
    Outdated,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub app: AppEntry,
    /// Theme name or absolute file path, resolved once at load time.
    pub icon: String,
    pub(super) handle: std::sync::OnceLock<widget::icon::Handle>,
    /// Our own entry (no `X-AliaDesk-Source`).
    pub own: bool,
    /// Own entries only: the menu file the desktop copy is made from.
    pub menu: Option<Managed>,
    /// The desktop file of this row, if any; `Some` means "on the desktop".
    pub desktop: Option<Managed>,
    /// A newer file of this AppImage.
    pub update: Option<Found>,
    pub problem: Option<Problem>,
}

impl Row {
    /// The own launcher this row is about, the menu entry first.
    pub fn entry(&self) -> Option<&Managed> {
        self.menu.as_ref().or(self.desktop.as_ref())
    }

    /// Looked up on first use; `load` does that in the background.
    pub(super) fn icon_handle(&self) -> &widget::icon::Handle {
        self.handle.get_or_init(|| {
            if self.icon.starts_with('/') {
                widget::icon::from_path(self.icon.clone().into())
            } else {
                let named = widget::icon::from_name(self.icon.as_str());
                // libcosmic has a cache of its own
                match named.clone().path() {
                    Some(p) if !p.exists() => match freedesktop_icons::lookup(&self.icon).find() {
                        Some(p) => widget::icon::from_path(p),
                        None => named.handle(),
                    },
                    _ => named.handle(),
                }
            }
        })
    }

    pub fn has_notice(&self) -> bool {
        self.update.is_some() || self.problem.is_some()
    }

    /// A copy of another app's launcher can only be removed.
    pub fn can_edit(&self) -> bool {
        self.own && self.problem != Some(Problem::NotInstalled)
    }

    pub fn on_desktop(&self) -> bool {
        self.desktop.is_some()
    }
}

/// Rows with a new version, other rows with a problem, and outdated desktop copies.
pub fn count_notices(rows: &[Row]) -> [usize; 3] {
    let updates = rows.iter().filter(|r| r.update.is_some()).count();
    let old = |r: &&Row| r.update.is_none() && r.problem == Some(Problem::Outdated);
    let outdated = rows.iter().filter(old).count();
    let all = rows.iter().filter(|r| r.has_notice()).count();
    [updates, all - updates - outdated, outdated]
}

fn notice(row: &Row) -> Option<String> {
    if let Some(f) = &row.update {
        let path = f.new.display().to_string();
        return Some(match &f.version {
            Some(v) => fl!("update-found", version = v.as_str(), path = path),
            None => fl!("update-found-unversioned", path = path),
        });
    }
    row.problem.as_ref().map(|p| match p {
        Problem::MissingTarget(t) => fl!("target-missing", path = t.display().to_string()),
        Problem::NotInstalled => fl!("app-not-installed"),
        Problem::Outdated => fl!("copy-outdated"),
    })
}

/// The button beside a notice.
fn remedy(row: &Row) -> (String, Message) {
    let id = row.app.id.clone();
    if row.update.is_some() {
        (fl!("replace-confirm"), Message::UpdateRow(id))
    } else if row.problem == Some(Problem::Outdated) {
        (fl!("copy-refresh"), Message::RefreshCopy(id))
    } else {
        (fl!("remove"), Message::OpenManage(id))
    }
}

/// Marks desktop copies of installed apps for which `outdated` holds.
pub fn mark_outdated(rows: &mut [Row], outdated: impl Fn(&AppEntry, &Managed) -> bool) {
    for row in rows.iter_mut().filter(|r| !r.own) {
        if row.desktop.as_ref().is_some_and(|d| outdated(&row.app, d)) {
            row.problem = Some(Problem::Outdated);
        }
    }
}

/// The line above the list that counts the notices; unfolded it lists them.
pub fn notices(rows: &[Row], open: bool, idle: bool) -> Option<Element<'_, Message>> {
    let [updates, problems, outdated] = count_notices(rows);
    let title = [
        (updates, fl!("notices-updates", count = updates)),
        (problems, fl!("notices-problems", count = problems)),
        (outdated, fl!("notices-outdated", count = outdated)),
    ]
    .into_iter()
    .filter_map(|(n, text)| (n > 0).then_some(text))
    .collect::<Vec<_>>()
    .join(" · ");
    if title.is_empty() {
        return None;
    }
    let space = cosmic::theme::spacing();
    let symbol = |name: &'static str| widget::icon::from_name(name).size(16).icon();
    let line = widget::button::custom(
        widget::row::with_capacity(3)
            .push(symbol("dialog-information-symbolic"))
            .push(widget::text::body(title.clone()).width(Length::Fill))
            .push(symbol(if open {
                "pan-up-symbolic"
            } else {
                "pan-down-symbolic"
            }))
            .spacing(space.space_s)
            .align_y(Alignment::Center),
    )
    .class(cosmic::theme::Button::ListItem(
        cosmic::theme::active().cosmic().corner_radii.radius_s,
    ))
    .padding([space.space_xxs, space.space_s])
    .width(Length::Fill)
    .name(title)
    .description(if open {
        fl!("notices-open")
    } else {
        fl!("notices-closed")
    })
    .on_press(Message::ToggleNotices);
    let entries = open.then(|| {
        let entries = rows.iter().filter_map(|row| {
            let (label, message) = remedy(row);
            let text = widget::column::with_capacity(2)
                .push(widget::text::body(&row.app.name).wrapping(Wrapping::WordOrGlyph))
                .push(widget::text::caption(notice(row)?).wrapping(Wrapping::WordOrGlyph))
                .width(Length::Fill);
            let entry = widget::row::with_capacity(3)
                .push(widget::icon(row.icon_handle().clone().refreshed()).size(32))
                .push(text)
                .push(widget::button::standard(label).on_press_maybe(idle.then_some(message)))
                .spacing(space.space_s)
                .align_y(Alignment::Center);
            Some(
                widget::container(entry)
                    .class(cosmic::theme::Container::Background)
                    .padding([space.space_xxs, space.space_s])
                    .width(Length::Fill)
                    .into(),
            )
        });
        widget::container(widget::scrollable(
            widget::column::with_children(entries.collect::<Vec<_>>()).spacing(space.space_xxs),
        ))
        .padding([0, space.space_xxs, space.space_xxs, space.space_xxs])
        .max_height(280.)
    });
    Some(
        widget::container(
            widget::column::with_capacity(2)
                .push(line)
                .push_maybe(entries),
        )
        .class(cosmic::theme::Container::Card)
        .width(Length::Fill)
        .into(),
    )
}

/// Sets the hint about a newer file on every own row, and clears old ones.
pub fn apply_updates(rows: &mut [Row], found: &[Found]) {
    for row in rows {
        let target = row
            .entry()
            .filter(|m| row.own && m.source.is_none())
            .and_then(|m| m.exec_target.as_deref());
        row.update = found
            .iter()
            .find(|f| target == Some(f.old.as_path()))
            .cloned();
    }
}

/// Scanned apps plus own desktop-only entries and desktop copies of apps that are not in
/// `installed`, sorted by name. `missing` tells whether the target of an entry is gone.
pub fn build(
    apps: Vec<AppEntry>,
    managed: &[Managed],
    installed: &HashSet<String>,
    missing: impl Fn(&Managed) -> bool,
    icon: impl Fn(Option<&str>) -> String,
) -> Vec<Row> {
    let own_menu: Vec<&Managed> = managed
        .iter()
        .filter(|m| m.location == Location::Menu && m.source.is_none())
        .collect();
    let own_desk: Vec<&Managed> = managed
        .iter()
        .filter(|m| m.location == Location::Desktop && m.source.is_none())
        .collect();

    // Pair each own menu entry with its desktop copy: same file name first, then same target
    // and display name (a copy can get a `-N` file name; an unrelated shortcut to the same
    // program keeps its own row).
    let mut pair: Vec<Option<usize>> = own_menu
        .iter()
        .map(|m| {
            own_desk
                .iter()
                .position(|d| d.path.file_name() == m.path.file_name())
        })
        .collect();
    for (i, m) in own_menu.iter().enumerate() {
        if pair[i].is_some() || m.exec_target.is_none() {
            continue;
        }
        pair[i] = (0..own_desk.len()).find(|j| {
            !pair.contains(&Some(*j))
                && own_desk[*j].exec_target == m.exec_target
                && own_desk[*j].name == m.name
        });
    }

    let mut rows: Vec<Row> = apps
        .into_iter()
        .map(|app| {
            let (own, menu, desktop) = match own_menu.iter().position(|m| m.path == app.path) {
                Some(i) => (
                    true,
                    Some(own_menu[i].clone()),
                    pair[i].map(|j| own_desk[j].clone()),
                ),
                None => (
                    false,
                    None,
                    managed
                        .iter()
                        .find(|m| {
                            m.location == Location::Desktop
                                && m.source.as_deref() == Some(app.id.as_str())
                        })
                        .cloned(),
                ),
            };
            Row {
                icon: icon(app.icon.as_deref()),
                handle: Default::default(),
                app,
                own,
                menu,
                desktop,
                update: None,
                problem: None,
            }
        })
        .collect();

    let own_only = own_desk
        .iter()
        .enumerate()
        .filter(|(j, _)| !pair.contains(&Some(*j)))
        .map(|(_, d)| *d);
    let orphans = managed.iter().filter(|m| {
        m.location == Location::Desktop && m.source.as_ref().is_some_and(|s| !installed.contains(s))
    });
    for d in own_only.chain(orphans) {
        let app = AppEntry {
            id: d
                .path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default(),
            name: d.name.clone(),
            comment: None,
            icon: d.icon.clone(),
            format: if d.appimage {
                Format::AppImage
            } else {
                Format::User
            },
            hidden: false,
            path: d.path.clone(),
        };
        rows.push(Row {
            icon: icon(app.icon.as_deref()),
            handle: Default::default(),
            app,
            own: true,
            menu: None,
            desktop: Some(d.clone()),
            update: None,
            problem: d.source.is_some().then_some(Problem::NotInstalled),
        });
    }
    for row in &mut rows {
        let broken = row.menu.iter().chain(&row.desktop).find(|m| missing(m));
        if row.own
            && let Some(target) = broken.and_then(|m| m.exec_target.clone())
        {
            row.problem = Some(Problem::MissingTarget(target));
        }
    }
    rows.sort_by_cached_key(|r| r.app.name.to_lowercase());
    rows
}

// iced measures 50 items per pass and keeps the previous offsets until the
// last pass. Independent sections finish in one pass, even after text reflows.
#[derive(Default)]
pub(super) struct Visible(Vec<cosmic::iced::widget::list::Content<usize>>);

impl Visible {
    pub fn new(indices: &[usize]) -> Self {
        Self(
            indices
                .chunks(50)
                .map(|part| part.iter().copied().collect())
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn view<'a>(
        &'a self,
        rows: &'a [Row],
        enabled: bool,
        idle: bool,
        pending: Option<&'a str>,
    ) -> Element<'a, Message> {
        // Decide once per layout, using the space left inside the scrollable.
        cosmic::iced::widget::responsive(move |size| {
            let compact = size.width < 600.;
            self.0
                .iter()
                .fold(
                    widget::column::with_capacity(self.0.len()),
                    |column, section| {
                        column.push(cosmic::iced::widget::List::new(
                            section,
                            move |_, &index| {
                                let row = &rows[index];
                                let toggling = pending == Some(row.app.id.as_str());
                                let space = cosmic::theme::spacing();
                                let mut item = widget::list_column();
                                if compact {
                                    item = item.list_item_padding([space.space_xxs, space.space_s]);
                                }
                                // not `List::spacing`: it moves the click areas off the rows
                                widget::container(
                                    item.add(view(row, enabled, idle, toggling, compact)),
                                )
                                .padding(cosmic::iced::padding::bottom(space.space_xxs))
                                .into()
                            },
                        ))
                    },
                )
                .into()
        })
        .height(Length::Shrink)
        .into()
    }
}

fn badge(format: Format) -> String {
    match format {
        Format::System => fl!("badge-system"),
        Format::Flatpak => fl!("badge-flatpak"),
        Format::Snap => fl!("badge-snap"),
        Format::AppImage => fl!("badge-appimage"),
        Format::User => fl!("badge-user"),
    }
}

/// One list row; the toggle is inactive unless `enabled` (desktop ready), edit and remove
/// unless `idle` (they also work without a desktop folder).
fn view(
    row: &Row,
    enabled: bool,
    idle: bool,
    toggling: bool,
    compact: bool,
) -> Element<'_, Message> {
    let icon = row.icon_handle().clone().refreshed();
    let mut text = widget::column::with_capacity(4)
        .push(widget::text::body(&row.app.name).wrapping(Wrapping::WordOrGlyph));
    if let Some(c) = &row.app.comment {
        text = text.push(widget::text::caption(c).wrapping(Wrapping::WordOrGlyph));
    }
    if let Some(hint) = notice(row) {
        text = text.push(widget::text::caption(hint).wrapping(Wrapping::WordOrGlyph));
    }
    if row.update.is_some() {
        text = text.push(
            widget::button::standard(fl!("replace-confirm"))
                .on_press_maybe(idle.then(|| Message::UpdateRow(row.app.id.clone()))),
        );
    }
    let id = row.app.id.clone();
    let button = |icon: &'static str, tip: String, msg: Message| {
        widget::tooltip(
            widget::button::icon(widget::icon::from_name(icon)).on_press_maybe(idle.then_some(msg)),
            widget::text(tip),
            widget::tooltip::Position::Bottom,
        )
    };
    let space = cosmic::theme::spacing();
    let info = widget::row::with_capacity(2)
        .push(widget::icon(icon).size(32))
        .push(text.width(Length::Fill))
        .spacing(space.space_s)
        .align_y(Alignment::Center);
    let hidden = row
        .app
        .hidden
        .then(|| widget::text::caption(fl!("hint-hidden")));
    let format = widget::text::caption(badge(row.app.format));
    let controls = if compact {
        widget::row::with_capacity(4).push(
            widget::column::with_capacity(2)
                .push(format)
                .push_maybe(hidden)
                .width(Length::Fill),
        )
    } else {
        widget::row::with_capacity(5)
            .push_maybe(hidden)
            .push(format)
    };
    let controls = controls
        .push_maybe(row.can_edit().then(|| {
            button(
                "edit-symbolic",
                fl!("edit"),
                Message::Edit(row.app.id.clone()),
            )
        }))
        .push_maybe(row.own.then(|| {
            button(
                "edit-delete-symbolic",
                fl!("remove"),
                Message::OpenManage(row.app.id.clone()),
            )
        }))
        .push(
            widget::toggler(row.on_desktop() ^ toggling)
                .duration(super::SWITCH_TIME)
                .spacing(8)
                .label(fl!("toggle-desktop"))
                .on_toggle_maybe(
                    (enabled || toggling).then_some(move |on| Message::Toggle(id.clone(), on)),
                ),
        )
        .spacing(if compact {
            space.space_xxs
        } else {
            space.space_s
        })
        .align_y(Alignment::Center);
    if compact {
        widget::column::with_capacity(2)
            .push(info)
            .push(controls)
            .spacing(space.space_xxs)
            .into()
    } else {
        info.push(controls).into()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const MENU: &str = "/h/.local/share/applications";
    const DESK: &str = "/h/Desktop";

    fn app(id: &str, path: &str) -> AppEntry {
        AppEntry {
            id: id.into(),
            name: id.into(),
            comment: None,
            icon: None,
            format: Format::System,
            hidden: false,
            path: path.into(),
        }
    }

    fn m(path: &str, loc: Location, source: Option<&str>, target: Option<&str>) -> Managed {
        Managed {
            path: path.into(),
            location: loc,
            name: PathBuf::from(path)
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .into(),
            icon: None,
            source: source.map(Into::into),
            appimage: false,
            exec_target: target.map(Into::into),
        }
    }

    fn rows(apps: Vec<AppEntry>, managed: &[Managed]) -> Vec<Row> {
        let ids = apps.iter().map(|a| a.id.clone()).collect();
        build(
            apps,
            managed,
            &ids,
            |_| false,
            |i| i.unwrap_or("fallback").into(),
        )
    }

    use cosmic::iced::{
        Size,
        advanced::{layout, renderer::Headless, widget::Tree},
    };

    pub fn renderer() -> cosmic::Renderer {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(cosmic::Renderer::new(
                Default::default(),
                14.into(),
                Some("tiny-skia"),
            ))
            .unwrap()
    }

    #[test]
    fn compact_row_wraps_unbroken_text_above_all_actions() {
        let renderer = renderer();
        let mut entry = app("test", "/app");
        entry.name = "W".repeat(80);
        entry.comment = Some("m".repeat(100));
        entry.format = Format::AppImage;
        entry.hidden = true;
        let mut entries = rows(vec![entry], &[m("/app", Location::Menu, None, None)]);
        entries[0].update = Some(Found {
            old: "/app".into(),
            new: format!("/{}", "p".repeat(100)).into(),
            version: Some("2.0".into()),
        });
        let mut item = view(&entries[0], true, true, false, true);
        let mut tree = Tree::new(&item);
        // 360 logical pixels minus the outer and inner margins.
        let limits = layout::Limits::new(Size::ZERO, Size::new(296., f32::INFINITY));
        let node = item.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let [info, controls] = node.children() else {
            panic!("expected stacked controls")
        };
        assert!(info.bounds().y + info.size().height <= controls.bounds().y);
        let text = &info.children()[1];
        let [lines @ .., update] = text.children() else {
            panic!("expected text")
        };
        assert_eq!(lines.len(), 3, "name, description and the new version");
        for line in lines {
            assert!(line.size().height > 32., "unbroken text did not wrap");
            assert!(line.size().width <= text.size().width);
        }
        assert!(update.size().width <= text.size().width);
        assert_eq!(controls.children().len(), 4);
        let mut right = 0.;
        for control in controls.children() {
            let bounds = control.bounds();
            assert!(bounds.x >= right && bounds.width > 0.);
            right = bounds.x + bounds.width;
        }
        assert!(right <= limits.max().width);
    }

    /// One line until it is opened, then one entry per row with a notice, also at 360 px.
    #[test]
    fn notices_unfold_below_one_line() {
        let renderer = renderer();
        let mut entries = rows(
            ["a", "b", "c"].map(|n| app(n, &format!("/{n}"))).to_vec(),
            &[],
        );
        assert!(notices(&entries, true, true).is_none());
        entries[0].update = Some(Found {
            old: "/a".into(),
            new: format!("/{}", "p".repeat(100)).into(),
            version: Some("2".into()),
        });
        entries[2].problem = Some(Problem::MissingTarget("/gone".into()));
        let sizes = |open| {
            let mut e = notices(&entries, open, true).unwrap();
            let mut tree = Tree::new(&e);
            let limits = layout::Limits::new(Size::ZERO, Size::new(328., 600.));
            let node = e.as_widget_mut().layout(&mut tree, &renderer, &limits);
            let parts = node.children()[0].children().to_vec();
            (node.size(), parts)
        };
        let (closed, parts) = sizes(false);
        assert_eq!(parts.len(), 1);
        assert!(closed.height < 60., "{closed:?}");
        let (open, parts) = sizes(true);
        assert!(open.height > closed.height && open.height <= 340. && open.width <= 328.);
        // container, scrollable, column
        let list = &parts[1].children()[0].children()[0];
        assert_eq!(list.children().len(), 2);
    }

    #[test]
    fn rows_do_not_touch() {
        let renderer = renderer();
        let entries = rows(vec![app("a", "/a"), app("b", "/b")], &[]);
        let height = |mut e: Element<'_, Message>| {
            let limits = layout::Limits::new(Size::ZERO, Size::new(1100., f32::INFINITY));
            let mut tree = Tree::new(&e);
            let node = e.as_widget_mut().layout(&mut tree, &renderer, &limits);
            node.size().height
        };
        let card = widget::list_column().add(view(&entries[0], true, true, false, false));
        let gap = f32::from(cosmic::theme::spacing().space_xxs);
        assert!(gap > 0.);
        let visible = Visible::new(&[0, 1]);
        assert_eq!(
            height(visible.view(&entries, true, true, None)),
            2. * (height(card.into()) + gap)
        );
    }

    #[test]
    fn resize_measures_all_rows_before_display() {
        let renderer = renderer();
        for count in [50, 51, 123] {
            let mut entries = rows(
                (0..count)
                    .map(|i| {
                        let mut a = app(&format!("app-{i:03}"), "/app");
                        if matches!(i, 6 | 49 | 50) {
                            a.name.push_str(&"W".repeat(48));
                            a.comment = Some(
                                "Long description with words that wrap when resized. ".repeat(3),
                            );
                            a.format = Format::AppImage;
                            a.hidden = true;
                        }
                        a
                    })
                    .collect(),
                &[],
            );
            for entry in &mut entries {
                entry.own = entry.app.hidden;
            }
            let visible = Visible::new(&(0..count).collect::<Vec<_>>());
            let mut list = visible.view(&entries, true, true, None);
            let mut tree = Tree::new(&list);
            let mut measure = |width| {
                let limits = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
                let layout = list.as_widget_mut().layout(&mut tree, &renderer, &limits);
                let mut bottom = 0.;
                let sections = layout.children()[0].children();
                assert_eq!(sections.len(), count.div_ceil(50));
                for section in sections {
                    let bounds = section.bounds();
                    assert_eq!(bounds.y, bottom, "gap or overlap at section boundary");
                    assert!(bounds.height > 0.);
                    bottom = bounds.y + bounds.height;
                }
                assert_eq!(bottom, layout.size().height);
                bottom
            };

            let wide = measure(1100.);
            assert!(wide > 0., "empty first frame for {count} rows");
            let narrow = measure(328.);
            assert!(narrow > wide, "stale positions for {count} rows");
            assert!(measure(599.) > measure(600.));
            assert_eq!(measure(1100.), wide);
        }
    }

    #[test]
    fn scanned_app_is_on_desktop_via_source() {
        let managed = [m(
            &format!("{DESK}/firefox.desktop"),
            Location::Desktop,
            Some("firefox.desktop"),
            None,
        )];
        let r = rows(
            vec![
                app("firefox.desktop", "/usr/share/applications/firefox.desktop"),
                app("gimp.desktop", "/usr/share/applications/gimp.desktop"),
            ],
            &managed,
        );
        assert_eq!(r.len(), 2);
        assert!(r[0].on_desktop() && !r[0].own && r[0].menu.is_none());
        assert!(!r[1].on_desktop() && !r[1].own);
        assert_eq!(r[0].icon, "fallback");
    }

    #[test]
    fn own_menu_entry_pairs_by_file_name_then_target() {
        let a = format!("{MENU}/aliadesk-a.desktop");
        let b = format!("{MENU}/aliadesk-b.desktop");
        let c = format!("{MENU}/aliadesk-c.desktop");
        let managed = [
            m(&a, Location::Menu, None, Some("/opt/a")),
            m(&b, Location::Menu, None, Some("/opt/b")),
            m(&c, Location::Menu, None, None),
            // same file name as a, but a different target: name wins
            m(
                &format!("{DESK}/aliadesk-a.desktop"),
                Location::Desktop,
                None,
                Some("/x"),
            ),
            // other file name, same target and display name as b
            Managed {
                name: "aliadesk-b".into(),
                ..m(
                    &format!("{DESK}/aliadesk-b-2.desktop"),
                    Location::Desktop,
                    None,
                    Some("/opt/b"),
                )
            },
            // same target as a, but another display name: an unrelated shortcut
            m(
                &format!("{DESK}/aliadesk-other.desktop"),
                Location::Desktop,
                None,
                Some("/opt/a"),
            ),
            // no target on either side must not pair with c
            m(
                &format!("{DESK}/aliadesk-z.desktop"),
                Location::Desktop,
                None,
                None,
            ),
        ];
        let r = rows(
            vec![
                app("aliadesk-a.desktop", &a),
                app("aliadesk-b.desktop", &b),
                app("aliadesk-c.desktop", &c),
            ],
            &managed,
        );
        let by = |id: &str| r.iter().find(|r| r.app.id == id).unwrap();
        let desk = |id: &str| by(id).desktop.as_ref().map(|d| d.path.clone());
        assert!(by("aliadesk-a.desktop").own);
        assert_eq!(
            by("aliadesk-a.desktop").menu.as_ref().unwrap().path,
            PathBuf::from(&a)
        );
        assert_eq!(
            desk("aliadesk-a.desktop"),
            Some(format!("{DESK}/aliadesk-a.desktop").into())
        );
        assert_eq!(
            desk("aliadesk-b.desktop"),
            Some(format!("{DESK}/aliadesk-b-2.desktop").into())
        );
        assert_eq!(desk("aliadesk-c.desktop"), None);
        // z and other are desktop-only: extra own rows, the paired ones are not
        assert_eq!(r.len(), 5);
        assert!(by("aliadesk-other.desktop").menu.is_none());
        let z = by("aliadesk-z.desktop");
        assert!(z.own && z.on_desktop() && z.menu.is_none());
        assert_eq!(z.app.format, Format::User);
    }

    #[test]
    fn updates_attach_to_the_row_of_the_old_file() {
        let own = |id: &str, target: &str| {
            let path = format!("{MENU}/{id}");
            let mut e = m(&path, Location::Menu, None, Some(target));
            e.appimage = true;
            (app(id, &path), e)
        };
        let (a, ma) = own("a.desktop", "/h/Applications/A-1.AppImage");
        let (b, mb) = own("b.desktop", "/h/Applications/B-1.AppImage");
        let mut r = rows(vec![a, b, app("c.desktop", "/usr/c.desktop")], &[ma, mb]);
        let found = Found {
            old: "/h/Applications/B-1.AppImage".into(),
            new: "/h/Downloads/B-2.AppImage".into(),
            version: Some("2".into()),
        };
        apply_updates(&mut r, std::slice::from_ref(&found));
        let got: Vec<_> = r.iter().map(|r| r.update.clone()).collect();
        assert_eq!(got, [None, Some(found), None]);
        apply_updates(&mut r, &[]);
        assert!(
            r.iter().all(|r| r.update.is_none()),
            "an old hint goes away"
        );
    }

    #[test]
    fn desktop_only_appimage_and_foreign_copies() {
        let mut img = m(
            &format!("{DESK}/aliadesk-tool.desktop"),
            Location::Desktop,
            None,
            Some("/h/Applications/t.AppImage"),
        );
        img.appimage = true;
        let copy = m(
            &format!("{DESK}/gone.desktop"),
            Location::Desktop,
            Some("gone.desktop"),
            None,
        );
        // hidden or broken, but still there: no row
        let ids = HashSet::from(["gone.desktop".to_owned()]);
        let managed = [img, copy];
        let r = build(vec![], &managed, &ids, |_| false, |_| String::new());
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].app.format, Format::AppImage);
        assert_eq!(r[0].app.id, "aliadesk-tool.desktop");
        // no longer installed: a row that can only be removed
        let r = rows(vec![], &managed);
        assert_eq!(r.len(), 2);
        let gone = r.iter().find(|r| r.app.id == "gone.desktop").unwrap();
        assert!(gone.own && gone.on_desktop() && !gone.can_edit());
        assert_eq!(gone.problem, Some(Problem::NotInstalled));
        assert!(gone.has_notice());
    }

    #[test]
    fn missing_targets_are_marked_and_an_update_keeps_the_mark() {
        let path = format!("{MENU}/a.desktop");
        let mut e = m(
            &path,
            Location::Menu,
            None,
            Some("/h/Applications/A-1.AppImage"),
        );
        e.appimage = true;
        let ids = HashSet::new();
        let apps = vec![app("a.desktop", &path), app("b.desktop", "/usr/b.desktop")];
        let mut r = build(apps, &[e], &ids, |_| true, |_| String::new());
        let missing = Some(Problem::MissingTarget(
            "/h/Applications/A-1.AppImage".into(),
        ));
        assert_eq!((&r[0].problem, &r[1].problem), (&missing, &None));
        assert!(r[0].can_edit());
        assert_eq!(count_notices(&r), [0, 1, 0]);
        let found = Found {
            old: "/h/Applications/A-1.AppImage".into(),
            new: "/h/Downloads/A-2.AppImage".into(),
            version: Some("2".into()),
        };
        apply_updates(&mut r, &[found]);
        assert_eq!(count_notices(&r), [1, 0, 0], "the update wins");
        apply_updates(&mut r, &[]);
        assert_eq!(count_notices(&r), [0, 1, 0], "and hides nothing for good");
        assert!(matches!(remedy(&r[0]).1, Message::OpenManage(_)));
    }

    #[test]
    fn outdated_copies_are_offered_a_renewal_not_a_removal() {
        let path = format!("{MENU}/own.desktop");
        let managed = [
            m("/d/a.desktop", Location::Desktop, Some("a.desktop"), None),
            m(&path, Location::Menu, None, None),
            m("/d/own.desktop", Location::Desktop, None, None),
        ];
        let apps = vec![
            app("a.desktop", "/usr/a.desktop"),
            app("b.desktop", "/usr/b.desktop"),
            app("own.desktop", &path),
        ];
        let ids = apps.iter().map(|a| a.id.clone()).collect();
        let mut r = build(apps, &managed, &ids, |_| false, |_| String::new());
        mark_outdated(&mut r, |_, _| true);
        let marked: Vec<_> = r.iter().filter(|r| r.has_notice()).collect();
        assert_eq!(marked.len(), 1, "only a copy of another app's launcher");
        assert_eq!(marked[0].app.id, "a.desktop");
        assert!(matches!(remedy(marked[0]).1, Message::RefreshCopy(id) if id == "a.desktop"));
        assert_eq!(count_notices(&r), [0, 0, 1]);
    }
}
