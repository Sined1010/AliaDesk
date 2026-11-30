// SPDX-License-Identifier: GPL-3.0-or-later

use super::config::Config;
use super::list::{self, Row};
use crate::core::error::{self, CoreError};
use crate::core::filter::{self, Filter};
use crate::core::fsops::Overwrite;
use crate::core::icons::icon_or_fallback;
use crate::core::integration::{self, DesktopStatus};
use crate::core::paths::XdgDirs;
use crate::core::scanner;
use crate::fl;
use cosmic::cosmic_config::{self, CosmicConfigEntry};
use cosmic::iced::{Length, Subscription};
use cosmic::prelude::*;
use cosmic::widget::{
    self, segmented_button,
    toaster::{Toast, ToastId, Toasts},
};
use std::{path::PathBuf, sync::Arc};

pub struct AppModel {
    core: cosmic::Core,
    config: Config,
    config_handle: Option<cosmic_config::Config>,
    /// Filter bar; its active item is the current filter.
    filters: segmented_button::SingleSelectModel,
    rows: Vec<Row>,
    /// Search text, RAM only.
    query: String,
    /// `None` until the first scan finished.
    status: Option<DesktopStatus>,
    /// A scan or file operation is running.
    busy: bool,
    /// App id and existing path waiting for the overwrite confirmation.
    confirm: Option<(String, PathBuf)>,
    toasts: Toasts<Message>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Search(String),
    SetFilter(segmented_button::Entity),
    Toggle(String, bool),
    ConfirmOverwrite(bool),
    Reload,
    Loaded(Vec<Row>, DesktopStatus),
    /// A file operation finished; with an app id, `Exists` asks to overwrite.
    Done(Option<String>, Result<(), Arc<CoreError>>),
    UpdateConfig(Config),
    CloseToast(ToastId),
}

impl cosmic::Application for AppModel {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;

    const APP_ID: &'static str = "io.github.sined1010.AliaDesk";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(
        core: cosmic::Core,
        _flags: Self::Flags,
    ) -> (Self, Task<cosmic::Action<Self::Message>>) {
        let config_handle = cosmic_config::Config::new(Self::APP_ID, Config::VERSION).ok();
        let config = config_handle
            .as_ref()
            .map(|h| Config::get_entry(h).unwrap_or_else(|(_errors, c)| c))
            .unwrap_or_default();
        let current = Filter::from_key(&config.filter).unwrap_or_default();
        let mut filters = segmented_button::SingleSelectModel::default();
        for f in Filter::ALL {
            let id = filters.insert().text(filter_label(f)).data(f).id();
            if f == current {
                filters.activate(id);
            }
        }
        let mut app = AppModel {
            core,
            config,
            config_handle,
            filters,
            rows: Vec::new(),
            query: String::new(),
            status: None,
            busy: true,
            confirm: None,
            toasts: Toasts::new(Message::CloseToast),
        };
        let title = app.update_title();
        (app, Task::batch([title, load()]))
    }

    fn header_end(&self) -> Vec<Element<'_, Self::Message>> {
        let button = widget::button::icon(widget::icon::from_name("view-refresh-symbolic"))
            .on_press_maybe((!self.busy).then_some(Message::Reload));
        vec![
            widget::tooltip(
                button,
                widget::text(fl!("reload")),
                widget::tooltip::Position::Bottom,
            )
            .into(),
        ]
    }

    fn dialog(&self) -> Option<Element<'_, Self::Message>> {
        let (_, path) = self.confirm.as_ref()?;
        Some(
            widget::dialog()
                .title(fl!("overwrite-title"))
                .body(fl!("overwrite-body", path = path.display().to_string()))
                .primary_action(
                    widget::button::destructive(fl!("overwrite-confirm"))
                        .on_press(Message::ConfirmOverwrite(true)),
                )
                .secondary_action(
                    widget::button::standard(fl!("cancel"))
                        .on_press(Message::ConfirmOverwrite(false)),
                )
                .into(),
        )
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let space = cosmic::theme::spacing();
        let filter = self.filter();
        let enabled = !self.busy && matches!(self.status, Some(DesktopStatus::Ready(_)));
        let banner = match &self.status {
            Some(DesktopStatus::Missing(_)) => Some(fl!("banner-desktop-missing")),
            Some(DesktopStatus::ReadOnly(p)) => Some(fl!(
                "banner-desktop-readonly",
                path = p.display().to_string()
            )),
            _ => None,
        };
        let visible: Vec<&Row> = self
            .rows
            .iter()
            .filter(|r| {
                filter::matches(
                    &r.app,
                    r.on_desktop(),
                    r.own,
                    &self.query,
                    filter,
                    self.config.show_hidden,
                )
            })
            .collect();
        let list: Element<_> = if visible.is_empty() && self.status.is_some() {
            widget::text::body(fl!("list-empty")).into()
        } else {
            visible
                .into_iter()
                .fold(widget::list_column(), |c, r| c.add(list::view(r, enabled)))
                .apply(widget::scrollable)
                .height(Length::Fill)
                .into()
        };
        let content = widget::column::with_capacity(4)
            .push_maybe(banner.map(|b| {
                widget::container(widget::text::body(b))
                    .class(cosmic::theme::Container::custom(
                        widget::warning::warning_container,
                    ))
                    .padding(space.space_xs)
                    .width(Length::Fill)
            }))
            .push(
                widget::search_input(fl!("search-placeholder"), &self.query)
                    .on_input(Message::Search)
                    .on_clear(Message::Search(String::new())),
            )
            .push(
                widget::segmented_control::horizontal(&self.filters)
                    .on_activate(Message::SetFilter),
            )
            .push(list)
            .spacing(space.space_s)
            .padding(space.space_s);
        widget::toaster(&self.toasts, content)
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        self.core()
            .watch_config::<Config>(Self::APP_ID)
            .map(|update| Message::UpdateConfig(update.config))
    }

    fn update(&mut self, message: Self::Message) -> Task<cosmic::Action<Self::Message>> {
        match message {
            Message::Search(q) => self.query = q,
            Message::SetFilter(id) => {
                self.filters.activate(id);
                let key = self.filter().key().to_owned();
                if let Some(h) = &self.config_handle {
                    let _ = self.config.set_filter(h, key); // nothing to show if it fails
                }
            }
            Message::UpdateConfig(config) => {
                let f = Filter::from_key(&config.filter).unwrap_or_default();
                let id = self
                    .filters
                    .iter()
                    .find(|id| self.filters.data::<Filter>(*id) == Some(&f));
                if let Some(id) = id {
                    self.filters.activate(id);
                }
                self.config = config;
            }
            Message::Reload if !self.busy => {
                self.busy = true;
                return load();
            }
            Message::Reload => {}
            Message::Loaded(rows, status) => {
                self.rows = rows;
                self.status = Some(status);
                self.busy = false;
            }
            Message::Toggle(id, on) => return self.toggle(id, on),
            Message::ConfirmOverwrite(yes) => {
                if let Some((id, _)) = self.confirm.take()
                    && yes
                    && let Some(row) = self.row(&id)
                {
                    self.busy = true;
                    return op(None, move |d| {
                        integration::link_app(d, &row.app, Overwrite::Confirmed).map(drop)
                    });
                }
            }
            Message::Done(confirm, result) => {
                if let (Some(id), Err(e)) = (confirm, &result)
                    && let CoreError::Exists(path) = &**e
                {
                    self.busy = false;
                    self.confirm = Some((id, path.clone()));
                    return Task::none();
                }
                let toast = match result {
                    Ok(()) => Task::none(),
                    Err(e) => self
                        .toasts
                        .push(Toast::new(error_text(&e)))
                        .map(cosmic::Action::App),
                };
                return Task::batch([toast, load()]);
            }
            Message::CloseToast(id) => self.toasts.remove(id),
        }
        Task::none()
    }
}

impl AppModel {
    fn update_title(&mut self) -> Task<cosmic::Action<Message>> {
        match self.core.main_window_id() {
            Some(id) => self.set_window_title(fl!("app-title"), id),
            None => Task::none(),
        }
    }

    fn filter(&self) -> Filter {
        self.filters
            .active_data::<Filter>()
            .copied()
            .unwrap_or_default()
    }

    fn row(&self, id: &str) -> Option<Row> {
        self.rows.iter().find(|r| r.app.id == id).cloned()
    }

    /// Own entries only touch their desktop copy; everything else links or unlinks the app.
    fn toggle(&mut self, id: String, on: bool) -> Task<cosmic::Action<Message>> {
        if self.busy || !matches!(self.status, Some(DesktopStatus::Ready(_))) {
            return Task::none();
        }
        let Some(row) = self.row(&id) else {
            return Task::none();
        };
        let task = match (row.own, on, row.menu, row.desktop) {
            (false, true, ..) => op(Some(id), move |d| {
                integration::link_app(d, &row.app, Overwrite::Never).map(drop)
            }),
            (false, false, ..) => op(None, move |d| integration::unlink_app(d, &id)),
            (true, false, _, Some(desk)) => op(None, move |_| integration::remove(&desk)),
            (true, true, Some(menu), _) => op(None, move |d| {
                integration::create(d, &integration::load(&menu)?, true, false).map(drop)
            }),
            _ => return Task::none(),
        };
        self.busy = true;
        task
    }
}

/// Runs blocking file work off the UI thread with fresh XDG dirs.
fn blocking<T: Send + 'static>(
    work: impl FnOnce(&XdgDirs) -> T + Send + 'static,
    done: impl FnOnce(T) -> Message + Send + 'static,
) -> Task<cosmic::Action<Message>> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || work(&XdgDirs::from_env()))
                .await
                .expect("file task panicked")
        },
        move |v| cosmic::Action::App(done(v)),
    )
}

fn load() -> Task<cosmic::Action<Message>> {
    blocking(
        |dirs| {
            let locales = freedesktop_desktop_entry::get_languages_from_env();
            let managed = integration::list_managed(dirs);
            let rows = list::build(scanner::scan(dirs, &locales), &managed, icon_or_fallback);
            (rows, integration::desktop_status(dirs))
        },
        |(rows, status)| Message::Loaded(rows, status),
    )
}

fn op(
    confirm: Option<String>,
    work: impl FnOnce(&XdgDirs) -> error::Result<()> + Send + 'static,
) -> Task<cosmic::Action<Message>> {
    blocking(work, move |r| Message::Done(confirm, r.map_err(Arc::new)))
}

fn filter_label(f: Filter) -> String {
    match f {
        Filter::All => fl!("filter-all"),
        Filter::OnDesktop => fl!("filter-on-desktop"),
        Filter::System => fl!("filter-system"),
        Filter::Flatpak => fl!("filter-flatpak"),
        Filter::Snap => fl!("filter-snap"),
        Filter::AppImage => fl!("filter-appimage"),
        Filter::Own => fl!("filter-own"),
    }
}

/// Toast text per error variant; only variants that carry a path show it.
fn error_text(e: &CoreError) -> String {
    match e {
        CoreError::Exists(p) => fl!("error-exists", path = p.display().to_string()),
        CoreError::NotManaged(p) => fl!("error-not-managed", path = p.display().to_string()),
        CoreError::UnsafePath(p) => fl!("error-unsafe-path", path = p.as_str()),
        CoreError::NotAppImage => fl!("error-not-appimage"),
        CoreError::Invalid(_) => fl!("error-invalid"),
        CoreError::DesktopUnavailable => fl!("error-desktop-unavailable"),
        CoreError::Io(_) => fl!("error-io"),
    }
}
