// SPDX-License-Identifier: GPL-3.0-or-later

use super::config::Config;
use super::list::{self, Row};
use super::manage_dialog::{self, Manage};
use super::new_dialog::{self, Draft, Field, PickTarget, Plan, Type, overwrite_for};
use super::settings::{self, appimage_dir, dir_allowed};
use super::update_dialog;
use crate::core::appimage::{
    self, ImportOptions, Kept, OldFile, RemoveScope, Removed, ReplaceOptions, ReplaceProbe,
    Replaced,
};
use crate::core::dropped::{self, Refused};
use crate::core::entry::{Kind, NewEntry};
use crate::core::error::{self, CoreError};
use crate::core::filter::{self, Filter};
use crate::core::fsops::make_executable;
use crate::core::generator::{self, CATEGORIES};
use crate::core::icons::{IconCheck, check_icon, icon_or_fallback};
use crate::core::integration::{self, DesktopStatus, Managed};
use crate::core::paths::{self, XdgDirs};
use crate::core::scanner;
use crate::core::updates::{self, Found};
use crate::fl;
use cosmic::cosmic_config::{self, CosmicConfigEntry};
use cosmic::dialog::file_chooser::{self, FileFilter};
use cosmic::iced::{
    Event, Length, Subscription,
    clipboard::dnd::DndAction,
    event,
    keyboard::{self, Key, Modifiers},
};
use cosmic::prelude::*;
use cosmic::widget::{
    self,
    about::About,
    segmented_button,
    toaster::{Toast, ToastId, Toasts},
};
use std::os::unix::fs::PermissionsExt;
use std::{collections::HashSet, io, path::PathBuf, sync::Arc};

/// Start flags; empty, but single-instance launching needs a `CosmicFlags` type.
#[derive(Clone, Debug, Default)]
pub struct Flags;

impl cosmic::app::CosmicFlags for Flags {
    type SubCommand = String;
    type Args = Vec<String>;
}

/// Id of the search field, for Ctrl+F.
const SEARCH_ID: &str = "search";

/// The one dialog slot.
enum Dialog {
    Form(Box<Draft>),
    Manage(Manage),
}

pub struct AppModel {
    core: cosmic::Core,
    config: Config,
    config_handle: Option<cosmic_config::Config>,
    /// Filter bar; its active item is the current filter.
    filters: segmented_button::SingleSelectModel,
    rows: Vec<Row>,
    visible: list::Visible,
    /// A desktop switch in flight. The next scan supplies the confirmed state.
    pending_toggle: Option<String>,
    /// Apps switched off in the desktop tab; they stay listed until the tab changes.
    kept: HashSet<String>,
    /// Search text, RAM only.
    query: String,
    /// `None` until the first scan finished.
    status: Option<DesktopStatus>,
    /// A scan or file operation is running.
    busy: bool,
    dialog: Option<Dialog>,
    /// Which field the open file chooser fills.
    picking: Option<PickTarget>,
    /// Result of the last folder scan; `None` until the user scans.
    scan: Option<Vec<PathBuf>>,
    /// Newer AppImage files from the last search; applied again after every load.
    found: Vec<Found>,
    /// Counts searches, so a late result of an older one is dropped.
    search_gen: u64,
    /// The line above the list is unfolded.
    notices_open: bool,
    /// The system's download folder, read once.
    system_downloads: Option<PathBuf>,
    /// Counts opened forms, so a late `Saved` never lands in a newer form.
    form_gen: u64,
    /// Refused AppImage folder, shown in the settings drawer.
    dir_error: Option<String>,
    /// The stored AppImage folder is not allowed, so `~/Applications` is in effect.
    dir_rejected: bool,
    /// Dropdown labels, built once because the dropdown borrows them.
    type_labels: Vec<String>,
    category_labels: Vec<String>,
    toasts: Toasts<Message>,
    about: About,
    /// The context drawer shows the about page instead of the settings.
    about_open: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    Search(String),
    SetFilter(segmented_button::Entity),
    Toggle(String, bool),
    ConfirmOverwrite(bool),
    Reload,
    Loaded(Result<(Vec<Row>, DesktopStatus), Arc<CoreError>>),
    /// A file operation finished.
    Done(Result<(), Arc<CoreError>>),
    UpdateConfig(Config),
    CloseToast(ToastId),
    OpenNew,
    /// Something was dropped on the window: a `text/uri-list`.
    Dropped(Vec<u8>),
    /// What the dropped file is; `None`: it is not there.
    DropChecked(Option<Kind>),
    /// Edit the own row with this app id.
    Edit(String),
    /// The entry to edit is read; the path is a new version to switch to.
    Opened(
        Vec<Managed>,
        Option<PathBuf>,
        Result<NewEntry, Arc<CoreError>>,
    ),
    Form(Field),
    PickFile(PickTarget),
    Picked(Option<PathBuf>),
    PickFailed,
    Submit,
    /// Save of the form with this generation finished.
    Saved(u64, Result<(), Arc<CoreError>>),
    /// Where the picked new version goes and whether the old one may be deleted.
    ReplaceProbed(PathBuf, ReplaceProbe),
    /// Answer to the question about the old file.
    ReplaceOld(OldFile),
    CancelReplace,
    Replaced(u64, Result<Replaced, Arc<CoreError>>),
    /// Checked AppImage folder from the picker; `None` = refused.
    SetAppImageDir(Option<PathBuf>),
    /// "Standard wiederherstellen": forget the stored AppImage folder.
    ResetAppImageDir,
    /// Background check of this stored folder: `true` = not allowed, the default applies.
    DirChecked(Option<PathBuf>, bool),
    /// Result of the search with this number.
    UpdatesFound(u64, Vec<Found>),
    /// Switch the own row with this app id to the version found for it.
    UpdateRow(String),
    /// Write the outdated desktop copy of the app with this id anew.
    RefreshCopy(String),
    ToggleNotices,
    SetUpdateSearch(bool),
    /// `None`: back to the system's folder.
    SetDownloadDir(Option<PathBuf>),
    /// Remove the own row with this app id.
    OpenManage(String),
    RemoveAppImage(RemoveScope),
    ConfirmRemove,
    RemovedAppImage(Result<Removed, Arc<CoreError>>),
    CloseDialog,
    ToggleSettings,
    ShowAbout,
    SetShowHidden(bool),
    ScanAppImages,
    Scanned(Vec<PathBuf>),
    /// Open the form for an AppImage found by the scan.
    Integrate(PathBuf),
}

impl cosmic::Application for AppModel {
    type Executor = cosmic::executor::Default;
    type Flags = Flags;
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
        Self::start(
            core,
            cosmic_config::Config::new(Self::APP_ID, Config::VERSION).ok(),
        )
    }

    fn header_start(&self) -> Vec<Element<'_, Self::Message>> {
        vec![
            widget::button::suggested(fl!("new-button"))
                .on_press_maybe(self.idle().then_some(Message::OpenNew))
                .into(),
        ]
    }

    fn header_end(&self) -> Vec<Element<'_, Self::Message>> {
        let tip = |icon: &'static str, text: String, msg: Option<Message>| {
            widget::tooltip(
                widget::button::icon(widget::icon::from_name(icon)).on_press_maybe(msg),
                widget::text(text),
                widget::tooltip::Position::Bottom,
            )
            .into()
        };
        vec![
            tip(
                "view-refresh-symbolic",
                fl!("reload"),
                self.idle().then_some(Message::Reload),
            ),
            tip(
                "open-menu-symbolic",
                fl!("settings"),
                Some(Message::ToggleSettings),
            ),
        ]
    }

    // also drawn while the drawer slides out
    fn context_drawer(&self) -> cosmic::widget::ContextDrawer<'_, Self::Message> {
        if self.about_open {
            // no links on the page, so the url callback is never called
            return widget::context_drawer(
                widget::about(&self.about, |_| Message::ToggleSettings),
                Message::ToggleSettings,
            )
            .title(fl!("about"));
        }
        widget::context_drawer(
            settings::view(
                &self.config,
                self.dir_rejected,
                self.scan.as_deref(),
                self.dir_error.as_deref(),
                self.system_downloads.as_deref(),
                !self.idle(),
            ),
            Message::ToggleSettings,
        )
        .title(fl!("settings"))
    }

    fn on_escape(&mut self) -> Task<cosmic::Action<Self::Message>> {
        match escape_message(
            self.dialog.as_ref(),
            self.core.show_context(),
            self.notices_open,
        ) {
            Some(m) => self.update(m),
            None => Task::none(),
        }
    }

    fn on_search(&mut self) -> Task<cosmic::Action<Self::Message>> {
        if self.dialog.is_some() {
            return Task::none(); // the search field is behind the dialog
        }
        widget::text_input::focus(widget::Id::new(SEARCH_ID))
    }

    fn dialog(&self) -> Option<Element<'_, Self::Message>> {
        Some(match self.dialog.as_ref()? {
            Dialog::Form(d) => match &d.overwrite {
                Some(path) => overwrite_dialog(path),
                None if d.shows_question() => update_dialog::view(d, self.busy),
                None => new_dialog::view(d, &self.type_labels, &self.category_labels, self.busy),
            },
            Dialog::Manage(m) => manage_dialog::view(m, self.busy),
        })
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let space = cosmic::theme::spacing();
        let enabled = self.idle() && matches!(self.status, Some(DesktopStatus::Ready(_)));
        let banner = match &self.status {
            Some(DesktopStatus::Missing(None)) => Some(fl!("banner-desktop-missing")),
            Some(DesktopStatus::Missing(Some(p))) => Some(fl!(
                "banner-desktop-missing-path",
                path = p.display().to_string()
            )),
            Some(DesktopStatus::ReadOnly(p)) => Some(fl!(
                "banner-desktop-readonly",
                path = p.display().to_string()
            )),
            _ => None,
        };
        let list: Element<_> = if self.status.is_none() && self.busy {
            widget::container(
                widget::column::with_capacity(2)
                    .push(widget::indeterminate_circular().size(36.).bar_height(3.))
                    .push(widget::text::body(fl!("loading-apps")))
                    .spacing(space.space_s)
                    .align_x(cosmic::iced::Alignment::Center),
            )
            .center(Length::Fill)
            .into()
        } else if self.visible.is_empty() && self.status.is_some() {
            widget::text::body(fl!("list-empty")).into()
        } else {
            super::wheel::smooth(
                widget::scrollable(self.visible.view(
                    &self.rows,
                    enabled,
                    self.idle(),
                    self.pending_toggle.as_deref(),
                ))
                .height(Length::Fill)
                .into(),
                self.pending_toggle.is_some(),
            )
        };
        // Always there, even if empty: libcosmic panics when the search field, a widget with
        // a fixed id, moves to another position in its column.
        let banner: Element<_> = match banner {
            Some(b) => widget::container(
                widget::container(widget::text::body(b))
                    .class(cosmic::theme::Container::custom(
                        widget::warning::warning_container,
                    ))
                    .padding(space.space_xs)
                    .width(Length::Fill),
            )
            .padding(cosmic::iced::padding::bottom(space.space_s))
            .into(),
            None => widget::Space::new().into(),
        };
        // in a column of its own: the list keeps its scroll position
        let head = widget::column::with_capacity(3)
            .push(
                widget::search_input(fl!("search-placeholder"), &self.query)
                    .id(widget::Id::new(SEARCH_ID))
                    .on_input(Message::Search)
                    .on_clear(Message::Search(String::new())),
            )
            .push(super::filter_bar::view(&self.filters))
            .push_maybe(list::notices(&self.rows, self.notices_open, self.idle()))
            .spacing(space.space_s);
        let page = widget::column::with_capacity(2)
            .push(head)
            .push(list)
            .spacing(space.space_s);
        let content = widget::column::with_capacity(2)
            .push(banner)
            .push(page)
            .padding(space.space_s);
        // Copy only: with Move the file manager could delete the file afterwards.
        let content = widget::dnd_destination(content, vec!["text/uri-list".into()])
            .id(widget::Id::new("drop"))
            .action(DndAction::Copy)
            .preferred_action(DndAction::Copy)
            .on_finish(|_, data, _, _, _| Message::Dropped(data));
        widget::toaster(&self.toasts, content)
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        Subscription::batch([
            self.core()
                .watch_config::<Config>(Self::APP_ID)
                .map(|update| Message::UpdateConfig(update.config)),
            event::listen_with(|event, _, _| match event {
                Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    shortcut(&key, modifiers)
                }
                _ => None,
            }),
        ])
    }

    fn update(&mut self, message: Self::Message) -> Task<cosmic::Action<Self::Message>> {
        match message {
            Message::Search(q) => {
                self.query = q;
                self.notices_open = false;
                self.refresh_list();
            }
            Message::SetFilter(id) => {
                if self.filters.data::<Filter>(id) != Some(&self.filter()) {
                    self.kept.clear();
                }
                self.filters.activate(id);
                self.notices_open = false;
                self.refresh_list();
                let key = self.filter().key().to_owned();
                if let Some(h) = &self.config_handle {
                    let _ = self.config.set_filter(h, key); // nothing to show if it fails
                }
            }
            Message::UpdateConfig(config) => {
                let f = Filter::from_key(&config.filter).unwrap_or_default();
                if f != self.filter() {
                    self.kept.clear();
                }
                let id = self
                    .filters
                    .iter()
                    .find(|id| self.filters.data::<Filter>(*id) == Some(&f));
                if let Some(id) = id {
                    self.filters.activate(id);
                }
                let search = |c: &Config| {
                    (
                        c.skip_update_search,
                        c.download_dir.clone(),
                        c.appimage_dir.clone(),
                    )
                };
                let search_changed = search(&self.config) != search(&config);
                self.config = config;
                self.refresh_list();
                // the AppImage folder may have changed: an open overwrite question is void
                if let Some(Dialog::Form(d)) = &mut self.dialog {
                    d.overwrite = None;
                }
                let check = self.check_dir();
                if search_changed {
                    return Task::batch([check, self.search_updates()]);
                }
                return check;
            }
            Message::Reload if !self.busy => {
                self.busy = true;
                return Task::batch([load(), self.search_updates()]);
            }
            Message::Reload => {}
            Message::Loaded(Ok((mut rows, status))) => {
                list::apply_updates(&mut rows, &self.found);
                // Keep native switch animation state if the row layout is unchanged.
                let same_layout = self.rows.len() == rows.len()
                    && self.rows.iter().zip(&rows).all(|(a, b)| {
                        a.app == b.app
                            && a.own == b.own
                            && a.update == b.update
                            && a.problem == b.problem
                            && (self.filter() != Filter::OnDesktop
                                || a.on_desktop() == b.on_desktop()
                                || self.kept.contains(&a.app.id))
                    });
                self.pending_toggle = None;
                self.rows = rows;
                if !same_layout {
                    self.refresh_list();
                }
                self.status = Some(status);
                self.busy = false;
            }
            Message::Loaded(Err(e)) => {
                self.pending_toggle = None;
                self.busy = false;
                return self.toast(error_text(&e));
            }
            Message::Toggle(id, on) => return self.toggle(id, on),
            Message::ConfirmOverwrite(yes) => match self.dialog.take() {
                Some(Dialog::Form(mut d)) => {
                    let confirmed = d.overwrite.take();
                    if !yes && let Some(r) = &mut d.replace {
                        if r.quick {
                            return Task::none(); // no form to go back to
                        }
                        (r.asking, r.choice) = (false, None);
                    }
                    self.dialog = Some(Dialog::Form(d));
                    if yes && confirmed.is_some() {
                        return self.submit(confirmed);
                    }
                }
                other => self.dialog = other,
            },
            Message::Done(result) => return self.done(result),
            Message::CloseToast(id) => self.toasts.remove(id),
            // Ctrl+N also arrives while a dialog is open
            Message::OpenNew if !self.busy && self.dialog.is_none() => {
                return self.open_form(Draft::new(Type::AppImage));
            }
            // like Ctrl+N: an open dialog is never replaced
            Message::Dropped(data) if !self.busy && self.dialog.is_none() => {
                return match dropped::path(&data) {
                    Ok(p) => blocking(
                        move |_| Ok(dropped::kind(&p)),
                        |r| Message::DropChecked(r.ok().flatten()),
                    ),
                    Err(Refused::NotOne) => self.toast(fl!("drop-one-only")),
                    Err(Refused::NotLocal) => self.toast(fl!("drop-not-local")),
                    Err(Refused::Launcher) => self.toast(fl!("drop-launcher")),
                };
            }
            Message::DropChecked(kind) if !self.busy && self.dialog.is_none() => {
                return match kind.and_then(Draft::dropped) {
                    Some(d) => self.open_form(d),
                    None => self.toast(fl!("drop-not-local")),
                };
            }
            Message::Edit(id) if !self.busy => {
                let Some(row) = self.row(&id).filter(Row::can_edit) else {
                    return Task::none();
                };
                let ms: Vec<Managed> = row.menu.into_iter().chain(row.desktop).collect();
                let Some(first) = ms.first().cloned() else {
                    return Task::none();
                };
                return blocking(
                    move |_| integration::load(&first),
                    move |r| Message::Opened(ms, None, r),
                );
            }
            Message::UpdateRow(id) if !self.busy => {
                let Some(row) = self.row(&id) else {
                    return Task::none();
                };
                let Some(new) = row.update.map(|f| f.new) else {
                    return Task::none();
                };
                let ms: Vec<Managed> = row.menu.into_iter().chain(row.desktop).collect();
                let Some(first) = ms.first().cloned() else {
                    return Task::none();
                };
                return blocking(
                    move |_| integration::load(&first),
                    move |r| Message::Opened(ms, Some(new), r),
                );
            }
            // a dialog opened meanwhile wins
            Message::Opened(ms, new, Ok(e)) if self.dialog.is_none() => {
                let mut d = Draft::edit(e, ms);
                if let Some(new) = new {
                    d.set_path(PickTarget::NewVersion, new);
                    if let Some(r) = &mut d.replace {
                        r.quick = true;
                    }
                }
                let form = self.open_form(d);
                return Task::batch([form, self.probe_replace()]);
            }
            Message::Opened(_, _, Ok(_)) => {}
            Message::Opened(_, _, Err(e)) => return self.toast(error_text(&e)),
            Message::Form(f) => {
                if let Some(Dialog::Form(d)) = &mut self.dialog {
                    d.update(f);
                }
            }
            Message::PickFile(t) if self.picking.is_none() => {
                self.picking = Some(t);
                return pick(t);
            }
            Message::PickFile(_) => {}
            Message::Picked(p) => {
                // a pick can change the import target: an open overwrite question is void
                if let Some(Dialog::Form(d)) = &mut self.dialog {
                    d.overwrite = None;
                }
                let (Some(t), Some(p)) = (self.picking.take(), p) else {
                    return Task::none();
                };
                if t == PickTarget::AppImageDir {
                    return blocking(
                        move |d| {
                            let canon = |p: &std::path::Path| {
                                std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
                            };
                            Ok(dir_allowed(&p, &canon(&p), &canon(&d.home)).then_some(p))
                        },
                        |r| Message::SetAppImageDir(r.ok().flatten()),
                    );
                } else if t == PickTarget::DownloadDir {
                    return self.update(Message::SetDownloadDir(Some(p)));
                } else if let Some(Dialog::Form(d)) = &mut self.dialog {
                    d.set_path(t, p);
                    let probe = probe(d);
                    return if t == PickTarget::NewVersion {
                        Task::batch([probe, self.probe_replace()])
                    } else {
                        probe
                    };
                }
            }
            Message::SetAppImageDir(Some(p)) => return self.set_appimage_dir(Some(p)),
            Message::SetAppImageDir(None) => self.dir_error = Some(fl!("appimage-dir-refused")),
            Message::ResetAppImageDir => return self.set_appimage_dir(None),
            // a late result for a folder that is no longer stored is void
            Message::DirChecked(dir, rejected) => {
                if dir == self.config.appimage_dir {
                    self.dir_rejected = rejected;
                }
            }
            Message::PickFailed => {
                self.picking = None;
                return self.report(fl!("pick-failed"));
            }
            Message::Submit => return self.submit(None),
            Message::ReplaceProbed(new, probe) => {
                if let Some(Dialog::Form(d)) = &mut self.dialog
                    && d.set_probe(&new, probe)
                    && d.shows_question()
                {
                    return self.submit(None);
                }
            }
            Message::ReplaceOld(choice) if !self.busy => {
                if let Some(Dialog::Form(d)) = &mut self.dialog
                    && let Some(r) = &mut d.replace
                {
                    r.choice = Some(choice);
                    return self.submit(None);
                }
            }
            Message::ReplaceOld(_) => {}
            // also for Esc
            Message::CancelReplace | Message::CloseDialog if self.is_replacing() => {}
            Message::CancelReplace => match &mut self.dialog {
                Some(Dialog::Form(d)) if d.replace.as_ref().is_some_and(|r| !r.quick) => {
                    d.replace_failed(None);
                }
                _ => return self.update(Message::CloseDialog),
            },
            Message::Replaced(generation, result) => {
                if let Some(Dialog::Form(d)) = &mut self.dialog
                    && let Some(r) = &mut d.replace
                {
                    r.running = false;
                }
                let note = match &result {
                    Ok(Replaced {
                        kept: Some(kept), ..
                    }) => self.toast(match kept {
                        Kept::ByRule => fl!("replace-kept"),
                        Kept::UsedBy(p) => {
                            fl!("replace-kept-used", path = p.display().to_string())
                        }
                    }),
                    _ => Task::none(),
                };
                if let Err(e) = &result
                    && !matches!(**e, CoreError::Exists(_))
                    && generation == self.form_gen
                    && let Some(Dialog::Form(d)) = &mut self.dialog
                {
                    d.replace_failed(match &**e {
                        CoreError::Unfinished { kept, .. } => Some(kept),
                        _ => None,
                    });
                }
                let saved = self.update(Message::Saved(generation, result.map(drop)));
                return Task::batch([note, saved]);
            }
            Message::Saved(generation, result) => {
                // the form this save came from, if it is still open
                let form = match &mut self.dialog {
                    Some(Dialog::Form(d)) if generation == self.form_gen => Some(d),
                    _ => None,
                };
                match (result, form) {
                    (Ok(()), form) => {
                        if form.is_some() {
                            self.dialog = None;
                        }
                        self.scan = None;
                    }
                    (Err(e), Some(d)) => {
                        // Only the AppImage file itself can exist (entries get a free name), and
                        // import checks that before writing anything: no reload, so the retry is
                        // not blocked by `busy`.
                        if let CoreError::Exists(p) = &*e {
                            d.overwrite = Some(p.clone());
                            self.busy = false;
                            return Task::none();
                        }
                        d.error = Some(error_text(&e));
                    }
                    // the form was cancelled meanwhile
                    (Err(e), None) => {
                        let note = self.toast(error_text(&e));
                        return Task::batch([note, load(), self.search_updates()]);
                    }
                }
                // errors reload too (above): an update may have written one of two files
                return Task::batch([load(), self.search_updates()]);
            }
            Message::OpenManage(id) if !self.busy => self.open_manage(&id),
            Message::RemoveAppImage(scope) => match self.dialog.take() {
                Some(Dialog::Manage(Manage::AppImage(_, t))) => match scope {
                    RemoveScope::MenuOnly => return self.remove_appimage(t, scope),
                    RemoveScope::Everything => {
                        self.dialog = Some(Dialog::Manage(Manage::Everything(t)));
                    }
                },
                other => self.dialog = other,
            },
            Message::ConfirmRemove if !self.busy => match self.dialog.take() {
                Some(Dialog::Manage(Manage::Remove(row))) => {
                    self.busy = true;
                    return op(move |d| {
                        row.menu
                            .iter()
                            .chain(&row.desktop)
                            .try_for_each(|m| integration::remove(d, m))
                    });
                }
                Some(Dialog::Manage(Manage::Everything(t))) => {
                    return self.remove_appimage(t, RemoveScope::Everything);
                }
                other => self.dialog = other,
            },
            Message::ConfirmRemove => {}
            Message::RemovedAppImage(result) => {
                let kept = result.as_ref().ok().and_then(kept_text);
                let note = kept.map_or_else(Task::none, |text| self.toast(text));
                return Task::batch([note, self.done(result.map(drop))]);
            }
            Message::CloseDialog => {
                self.dialog = None;
                self.picking = None;
            }
            Message::ToggleSettings => {
                let show = !self.core.show_context();
                if show {
                    self.about_open = false; // closing, the page stays until it is gone
                }
                self.set_show_context(show);
            }
            Message::ShowAbout => {
                self.about_open = true;
                self.set_show_context(true);
            }
            Message::SetShowHidden(on) => {
                let stored = self.store(Config::set_show_hidden, |c| &mut c.show_hidden, on);
                self.refresh_list();
                return stored;
            }
            Message::UpdatesFound(generation, found) => {
                if generation == self.search_gen {
                    self.set_found(found);
                }
            }
            Message::RefreshCopy(id) if !self.busy => {
                let Some(row) = self.row(&id) else {
                    return Task::none();
                };
                let Some(copy) = row.desktop else {
                    return Task::none();
                };
                self.busy = true;
                return op(move |_| integration::refresh_copy(&row.app, &copy));
            }
            Message::ToggleNotices => self.notices_open = !self.notices_open,
            Message::SetUpdateSearch(on) => {
                let set = Config::set_skip_update_search;
                let stored = self.store(set, |c| &mut c.skip_update_search, !on);
                return Task::batch([stored, self.search_updates()]);
            }
            Message::SetDownloadDir(dir) => {
                let stored = self.store(Config::set_download_dir, |c| &mut c.download_dir, dir);
                return Task::batch([stored, self.search_updates()]);
            }
            Message::ScanAppImages => {
                let dir = self.config.appimage_dir.clone();
                return blocking(
                    move |d| {
                        let dir = appimage_dir(dir.as_deref(), &d.home);
                        Ok(appimage::scan_unintegrated(
                            &dir,
                            &integration::list_managed(d),
                        ))
                    },
                    |r| Message::Scanned(r.unwrap_or_default()),
                );
            }
            Message::Scanned(found) => self.scan = Some(found),
            Message::Integrate(p) if !self.busy => {
                // already in the AppImage folder: the default placement (in place) fits
                let mut d = Draft::new(Type::AppImage);
                d.set_path(PickTarget::File, p);
                return self.open_form(d);
            }
            // blocked while a file operation runs
            Message::OpenNew
            | Message::Dropped(_)
            | Message::DropChecked(_)
            | Message::Edit(_)
            | Message::UpdateRow(_)
            | Message::RefreshCopy(_)
            | Message::OpenManage(_)
            | Message::Integrate(_) => {}
        }
        Task::none()
    }
}

impl AppModel {
    /// Without `config_handle` nothing is read from or written to the stored settings.
    fn start(
        core: cosmic::Core,
        config_handle: Option<cosmic_config::Config>,
    ) -> (Self, Task<cosmic::Action<Message>>) {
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
            visible: list::Visible::default(),
            pending_toggle: None,
            kept: HashSet::new(),
            query: String::new(),
            status: None,
            busy: true,
            dialog: None,
            picking: None,
            scan: None,
            found: Vec::new(),
            search_gen: 0,
            notices_open: false,
            system_downloads: paths::download_dir(&XdgDirs::from_env().home),
            form_gen: 0,
            dir_error: None,
            dir_rejected: false,
            type_labels: Type::ALL.into_iter().map(type_label).collect(),
            category_labels: std::iter::once(fl!("category-none"))
                .chain(CATEGORIES.into_iter().map(category_label))
                .collect(),
            toasts: Toasts::new(Message::CloseToast),
            about: About::default()
                .name(fl!("app-title"))
                .icon(widget::icon::from_name(
                    <Self as cosmic::Application>::APP_ID,
                ))
                .version(env!("CARGO_PKG_VERSION"))
                .comments(fl!("about-comments")),
            about_open: false,
        };
        let title = app.update_title();
        let check = app.check_dir();
        let search = app.search_updates();
        (app, Task::batch([title, load(), check, search]))
    }

    /// Changes one setting. If it cannot be written, it holds until the end and a toast says so.
    fn store<T>(
        &mut self,
        set: fn(&mut Config, &cosmic_config::Config, T) -> Result<bool, cosmic_config::Error>,
        field: fn(&mut Config) -> &mut T,
        value: T,
    ) -> Task<cosmic::Action<Message>> {
        let stored = match &self.config_handle {
            Some(h) => set(&mut self.config, h, value).is_ok(),
            None => {
                *field(&mut self.config) = value;
                false
            }
        };
        if stored {
            return Task::none();
        }
        self.toast(fl!("setting-not-stored"))
    }

    fn set_appimage_dir(&mut self, dir: Option<PathBuf>) -> Task<cosmic::Action<Message>> {
        let stored = self.store(Config::set_appimage_dir, |c| &mut c.appimage_dir, dir);
        self.scan = None;
        self.dir_error = None;
        self.dir_rejected = false; // checked by the picker, or the default
        Task::batch([stored, self.search_updates()])
    }

    fn update_title(&mut self) -> Task<cosmic::Action<Message>> {
        match self.core.main_window_id() {
            Some(id) => self.set_window_title(fl!("app-title"), id),
            None => Task::none(),
        }
    }

    /// Finds out off the UI thread whether the stored AppImage folder is in effect.
    fn check_dir(&self) -> Task<cosmic::Action<Message>> {
        let dir = self.config.appimage_dir.clone();
        let stored = dir.clone();
        blocking(
            move |d| {
                Ok(dir
                    .as_deref()
                    .is_some_and(|p| appimage_dir(Some(p), &d.home) != p))
            },
            move |r| Message::DirChecked(stored, r.unwrap_or(false)),
        )
    }

    /// Looks for newer files of our AppImages off the UI thread. Switched off, no folder is
    /// read and old hints go away.
    fn search_updates(&mut self) -> Task<cosmic::Action<Message>> {
        self.search_gen += 1;
        if self.config.skip_update_search {
            self.set_found(Vec::new());
            return Task::none();
        }
        let generation = self.search_gen;
        let dir = self.config.appimage_dir.clone();
        let downloads = self
            .config
            .download_dir
            .clone()
            .or_else(|| self.system_downloads.clone());
        blocking(
            move |d| {
                let folders: Vec<_> = std::iter::once(appimage_dir(dir.as_deref(), &d.home))
                    .chain(downloads)
                    .collect();
                Ok(updates::find(&integration::list_managed(d), &folders))
            },
            move |r| Message::UpdatesFound(generation, r.unwrap_or_default()),
        )
    }

    fn set_found(&mut self, found: Vec<Found>) {
        if found != self.found {
            self.found = found;
            list::apply_updates(&mut self.rows, &self.found);
            self.refresh_list();
        }
    }

    fn refresh_list(&mut self) {
        self.notices_open &= self.rows.iter().any(Row::has_notice);
        let indices = visible_indices(
            &self.rows,
            &self.kept,
            &self.query,
            self.filter(),
            self.config.show_hidden,
        );
        self.visible = list::Visible::new(&indices);
    }

    fn filter(&self) -> Filter {
        self.filters
            .active_data::<Filter>()
            .copied()
            .unwrap_or_default()
    }

    fn toast(&mut self, text: String) -> Task<cosmic::Action<Message>> {
        self.toasts.push(Toast::new(text)).map(cosmic::Action::App)
    }

    /// Inside the form the error is shown there, since a toast would sit behind the dialog.
    fn report(&mut self, text: String) -> Task<cosmic::Action<Message>> {
        match &mut self.dialog {
            Some(Dialog::Form(d)) => {
                d.error = Some(text);
                Task::none()
            }
            _ => self.toast(text),
        }
    }

    fn done(&mut self, result: Result<(), Arc<CoreError>>) -> Task<cosmic::Action<Message>> {
        if result.is_err() {
            self.pending_toggle = None;
        }
        let toast = match result {
            Ok(()) => Task::none(),
            Err(e) => self.toast(error_text(&e)),
        };
        Task::batch([toast, load()])
    }

    fn open_form(&mut self, d: Draft) -> Task<cosmic::Action<Message>> {
        self.form_gen += 1;
        self.picking = None;
        let probe = probe(&d);
        self.dialog = Some(Dialog::Form(Box::new(d)));
        probe
    }

    /// `confirmed`: the exact path the user agreed to overwrite. It only counts if the
    /// import target, recomputed now, is still that path; otherwise `Exists` asks again.
    fn submit(&mut self, confirmed: Option<PathBuf>) -> Task<cosmic::Action<Message>> {
        if self.busy {
            return Task::none();
        }
        let Some(Dialog::Form(d)) = &mut self.dialog else {
            return Task::none();
        };
        let Some(plan) = d.plan() else {
            return Task::none();
        };
        d.error = None;
        if d.needs_answer() {
            if let Some(r) = &mut d.replace {
                r.asking = true;
            }
            return Task::none();
        }
        self.busy = true;
        let generation = self.form_gen;
        let dir = self.config.appimage_dir.clone();
        if let Plan::Replace {
            row,
            entry,
            old,
            new,
            options,
        } = plan
        {
            if let Some(r) = &mut d.replace {
                r.running = true;
            }
            return blocking(
                move |dirs| {
                    let dir = appimage_dir(dir.as_deref(), &dirs.home);
                    let target = appimage::planned_target(&dir, &new, options.placement);
                    let o = ReplaceOptions {
                        overwrite_appimage: overwrite_for(confirmed.as_deref(), target.as_deref()),
                        ..options
                    };
                    appimage::replace(dirs, &dir, &old, &new, &row, &entry, &o)
                },
                move |r| Message::Replaced(generation, r),
            );
        }
        blocking(
            move |dirs| match plan {
                Plan::Update(ms, e, chmod) => {
                    prepare(&e, chmod)?;
                    appimage::update(dirs, &ms, e)
                }
                Plan::Import(src, o) => {
                    let dir = appimage_dir(dir.as_deref(), &dirs.home);
                    let target = appimage::planned_target(&dir, &src, o.placement);
                    let o = ImportOptions {
                        overwrite_appimage: overwrite_for(confirmed.as_deref(), target.as_deref()),
                        ..o
                    };
                    appimage::import(dirs, &dir, &src, &o).map(drop)
                }
                Plan::Replace { .. } => unreachable!("handled above"),
                Plan::Create(e, desktop, menu, chmod) => {
                    prepare(&e, chmod)?;
                    integration::create(dirs, &e, desktop, menu).map(drop)
                }
            },
            move |r| Message::Saved(generation, r),
        )
    }

    fn is_replacing(&self) -> bool {
        matches!(&self.dialog, Some(Dialog::Form(d)) if d.is_replacing())
    }

    fn probe_replace(&self) -> Task<cosmic::Action<Message>> {
        let Some(Dialog::Form(d)) = &self.dialog else {
            return Task::none();
        };
        let (Some(r), Some(new)) = (&d.replace, d.file.clone()) else {
            return Task::none();
        };
        let (old, file) = (r.old.clone(), new.clone());
        let dir = self.config.appimage_dir.clone();
        blocking(
            move |d| {
                let dir = appimage_dir(dir.as_deref(), &d.home);
                Ok(appimage::probe_replace(d, &dir, &old, &file))
            },
            move |r| match r {
                Ok(probe) => Message::ReplaceProbed(new, probe),
                Err(_) => Message::CancelReplace,
            },
        )
    }

    fn remove_appimage(
        &mut self,
        target: PathBuf,
        scope: RemoveScope,
    ) -> Task<cosmic::Action<Message>> {
        self.busy = true;
        let dir = self.config.appimage_dir.clone();
        blocking(
            move |d| appimage::remove(d, &appimage_dir(dir.as_deref(), &d.home), &target, scope),
            Message::RemovedAppImage,
        )
    }

    /// The remove confirmation for an own row: plain, or graded for an AppImage.
    fn open_manage(&mut self, id: &str) {
        let Some(row) = self.row(id).filter(|r| r.own) else {
            return;
        };
        let target = row
            .menu
            .as_ref()
            .or(row.desktop.as_ref())
            .filter(|m| m.appimage && m.source.is_none())
            .and_then(|m| m.exec_target.clone());
        self.dialog = Some(Dialog::Manage(match target {
            Some(t) => Manage::AppImage(Box::new(row), t),
            None => Manage::Remove(Box::new(row)),
        }));
    }

    /// Buttons and switches look usable. A desktop switch takes a moment only: locking them
    /// all meanwhile would flicker, and `update` ignores what is clicked until it is done.
    fn idle(&self) -> bool {
        !self.busy || self.pending_toggle.is_some()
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
            // a foreign file of the same name is never replaced: `Exists` shows as a toast
            (false, true, ..) => op(move |d| integration::link_app(d, &row.app).map(drop)),
            (false, false, ..) => op(move |d| integration::unlink_app(d, &row.app.id)),
            // desktop-only (web link, file, folder, ...): switching off deletes it, so ask first
            (true, false, None, Some(_)) => {
                self.open_manage(&id);
                return Task::none();
            }
            (true, false, _, Some(desk)) => op(move |d| integration::remove(d, &desk)),
            (true, true, Some(menu), None) => {
                op(move |d| integration::copy_to_desktop(d, &menu).map(drop))
            }
            _ => return Task::none(),
        };
        if !on && self.filter() == Filter::OnDesktop {
            self.kept.insert(id.clone());
        }
        self.pending_toggle = Some(id);
        self.busy = true;
        task
    }
}

/// Row indices the list shows; `kept` rows count as on the desktop.
fn visible_indices(
    rows: &[Row],
    kept: &HashSet<String>,
    query: &str,
    filter: Filter,
    show_hidden: bool,
) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let on_desktop = r.on_desktop() || kept.contains(&r.app.id);
            filter::matches(&r.app, on_desktop, r.own, query, filter, show_hidden).then_some(i)
        })
        .collect()
}

/// Runs blocking file work off the UI thread with fresh XDG dirs.
fn blocking<T: Send + 'static>(
    work: impl FnOnce(&XdgDirs) -> error::Result<T> + Send + 'static,
    done: impl FnOnce(Result<T, Arc<CoreError>>) -> Message + Send + 'static,
) -> Task<cosmic::Action<Message>> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || work(&XdgDirs::from_env()))
                .await
                .unwrap_or_else(|_| Err(CoreError::Io(io::Error::other("file task failed"))))
        },
        move |r| cosmic::Action::App(done(r.map_err(Arc::new))),
    )
}

/// Validates the entry, then makes its program executable if asked: a refused entry
/// never leaves a chmod behind.
fn prepare(e: &NewEntry, chmod: bool) -> error::Result<()> {
    generator::render(e)?;
    if chmod && let Kind::Executable(p) = &e.kind {
        make_executable(p)?;
    }
    Ok(())
}

fn load() -> Task<cosmic::Action<Message>> {
    blocking(
        |dirs| {
            let locales = freedesktop_desktop_entry::get_languages_from_env();
            let managed = integration::list_managed(dirs);
            let apps = scanner::scan(dirs, &locales);
            // fills the icon cache, `build` asks for each icon again
            in_parallel(&apps, |a| {
                icon_or_fallback(a.icon.as_deref());
            });
            let mut rows = list::build(
                apps,
                &managed,
                &scanner::installed_ids(dirs),
                integration::target_missing,
                icon_or_fallback,
            );
            list::mark_outdated(&mut rows, integration::outdated);
            // Older shortcuts keep their original files. Preview their icon in memory only.
            for row in &rows {
                if row.own
                    && row.icon == crate::core::icons::FALLBACK_ICON
                    && let Some(entry) = row
                        .menu
                        .as_ref()
                        .or(row.desktop.as_ref())
                        .filter(|m| m.appimage && m.source.is_none())
                    && let Some(path) = entry.exec_target.as_deref().filter(|p| p.is_absolute())
                    && let Some(bytes) = crate::core::appimage_icon::preview(path)
                {
                    let _ = row.handle.set(widget::icon::from_raster_bytes(bytes));
                }
            }
            in_parallel(&rows, |r| {
                r.icon_handle();
            });
            Ok((rows, integration::desktop_status(dirs)))
        },
        Message::Loaded,
    )
}

/// Looking up an icon takes a millisecond or two, and there are a hundred of them.
fn in_parallel<T: Sync>(items: &[T], work: impl Fn(&T) + Sync) {
    std::thread::scope(|s| {
        for part in items.chunks(items.len().div_ceil(4).max(1)) {
            s.spawn(|| part.iter().for_each(&work));
        }
    });
}

fn op(
    work: impl FnOnce(&XdgDirs) -> error::Result<()> + Send + 'static,
) -> Task<cosmic::Action<Message>> {
    blocking(work, Message::Done)
}

/// Background check of the form's file (execute bit) and icon (`check_icon`).
fn probe(d: &Draft) -> Task<cosmic::Action<Message>> {
    let (file, icon) = (d.file.clone(), d.icon.clone());
    let (f, i) = (file.clone(), icon.clone());
    blocking(
        move |_| {
            let needs_exec = f
                .as_ref()
                .and_then(|f| std::fs::metadata(f).ok())
                .is_some_and(|m| m.permissions().mode() & 0o111 == 0);
            let warn = i.as_deref().is_some_and(|i| {
                matches!(
                    check_icon(i),
                    IconCheck::Unsupported(_) | IconCheck::Missing(_)
                )
            });
            Ok((needs_exec, warn))
        },
        move |r| {
            let (needs_exec, warn) = r.unwrap_or_default();
            Message::Form(Field::Probed(file, icon, needs_exec, warn))
        },
    )
}

/// Opens the portal file chooser; the result goes to the field in `AppModel::picking`.
fn pick(t: PickTarget) -> Task<cosmic::Action<Message>> {
    let mut dialog = file_chooser::open::Dialog::new().title(fl!("pick-title"));
    if t == PickTarget::Icon {
        dialog = dialog.filter(
            FileFilter::new(&fl!("icon-filter"))
                .glob("*.svg")
                .glob("*.png")
                .glob("*.xpm"),
        );
    }
    let folder = matches!(
        t,
        PickTarget::Folder
            | PickTarget::Workdir
            | PickTarget::AppImageDir
            | PickTarget::DownloadDir
    );
    Task::perform(
        async move {
            let r = if folder {
                dialog.open_folder().await
            } else {
                dialog.open_file().await
            };
            match r {
                Ok(r) => Message::Picked(r.url().to_file_path().ok()),
                Err(file_chooser::Error::Cancelled) => Message::Picked(None),
                Err(_) => Message::PickFailed,
            }
        },
        cosmic::Action::App,
    )
}

fn overwrite_dialog(path: &std::path::Path) -> Element<'_, Message> {
    widget::dialog()
        .title(fl!("overwrite-title"))
        .body(fl!("overwrite-body", path = path.display().to_string()))
        .primary_action(
            widget::button::destructive(fl!("overwrite-confirm"))
                .on_press(Message::ConfirmOverwrite(true)),
        )
        .secondary_action(
            widget::button::standard(fl!("cancel")).on_press(Message::ConfirmOverwrite(false)),
        )
        .into()
}

/// Why the AppImage is still there after "Alles entfernen".
fn kept_text(r: &Removed) -> Option<String> {
    let path = r.kept_file.as_ref()?.display().to_string();
    Some(match &r.used_by {
        Some(by) => fl!("kept-file-used", path = path, by = by.display().to_string()),
        None => fl!("kept-file", path = path),
    })
}

fn type_label(t: Type) -> String {
    match t {
        Type::AppImage => fl!("type-appimage"),
        Type::Program => fl!("type-program"),
        Type::Open => fl!("type-open"),
        Type::Url => fl!("type-url"),
    }
}

fn category_label(c: &str) -> String {
    match c {
        "AudioVideo" => fl!("cat-audiovideo"),
        "Audio" => fl!("cat-audio"),
        "Video" => fl!("cat-video"),
        "Development" => fl!("cat-development"),
        "Education" => fl!("cat-education"),
        "Game" => fl!("cat-game"),
        "Graphics" => fl!("cat-graphics"),
        "Network" => fl!("cat-network"),
        "Office" => fl!("cat-office"),
        "Science" => fl!("cat-science"),
        "Settings" => fl!("cat-settings"),
        "System" => fl!("cat-system"),
        "Utility" => fl!("cat-utility"),
        other => other.to_owned(),
    }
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
        // `%` and `=` are refused in a program path (see build_exec): renaming fixes it
        CoreError::UnsafePath(p) if p.starts_with('/') && p.contains(['%', '=']) => {
            fl!("error-unsafe-rename", path = p.as_str())
        }
        CoreError::UnsafePath(p) => fl!("error-unsafe-path", path = p.as_str()),
        CoreError::NotAppImage => fl!("error-not-appimage"),
        CoreError::Invalid(d) if d.is_empty() => fl!("error-invalid"),
        CoreError::Invalid(d) => fl!("error-invalid-detail", detail = d.as_str()),
        CoreError::SameFile => fl!("error-same-file"),
        CoreError::Unfinished { kept, reason } => fl!(
            "error-unfinished",
            path = kept.display().to_string(),
            reason = error_text(reason)
        ),
        CoreError::Kept { path, reason } => fl!(
            "error-kept",
            path = path.display().to_string(),
            reason = error_text(reason)
        ),
        CoreError::Launcher { path, reason } => fl!(
            "error-launcher",
            path = path.display().to_string(),
            reason = error_text(reason)
        ),
        CoreError::DesktopUnavailable => fl!("error-desktop-unavailable"),
        CoreError::Io(e) => fl!("error-io", reason = e.to_string()),
    }
}

/// Ctrl+N, and nothing with more keys held down.
fn shortcut(key: &Key, modifiers: Modifiers) -> Option<Message> {
    let n = matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("n"));
    (n && modifiers == Modifiers::CTRL).then_some(Message::OpenNew)
}

/// What Esc does: the same as the cancel button of the open dialog, else close the drawer,
/// else fold the notices.
fn escape_message(
    dialog: Option<&Dialog>,
    drawer_open: bool,
    notices_open: bool,
) -> Option<Message> {
    match dialog {
        Some(Dialog::Form(d)) if d.overwrite.is_some() => Some(Message::ConfirmOverwrite(false)),
        Some(Dialog::Form(d)) if d.shows_question() => Some(Message::CancelReplace),
        Some(_) => Some(Message::CloseDialog),
        None if drawer_open => Some(Message::ToggleSettings),
        None => notices_open.then_some(Message::ToggleNotices),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::Application;
    use cosmic::iced::advanced::{clipboard, renderer::Headless, renderer::Style};
    use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
    use cosmic::iced::{Color, Size, mouse::Cursor, window};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    #[test]
    fn escape_cancels_the_innermost_layer() {
        let esc = |d: Option<&Dialog>, drawer| format!("{:?}", escape_message(d, drawer, true));
        let mut draft = Draft::new(Type::AppImage);
        assert_eq!(
            esc(Some(&Dialog::Form(Box::new(draft.clone()))), true),
            "Some(CloseDialog)"
        );
        draft.overwrite = Some("/h/x.desktop".into());
        assert_eq!(
            esc(Some(&Dialog::Form(Box::new(draft))), false),
            "Some(ConfirmOverwrite(false))"
        );
        let mut asking = new_version();
        asking.replace.as_mut().unwrap().asking = true;
        assert_eq!(
            esc(Some(&Dialog::Form(Box::new(asking))), false),
            "Some(CancelReplace)"
        );
        let manage = Dialog::Manage(Manage::Everything("/h/a.AppImage".into()));
        assert_eq!(esc(Some(&manage), false), "Some(CloseDialog)");
        assert_eq!(esc(None, true), "Some(ToggleSettings)");
        assert_eq!(esc(None, false), "Some(ToggleNotices)");
        assert!(escape_message(None, false, false).is_none());
    }

    fn new_version() -> Draft {
        let mut d = Draft::edit(
            NewEntry {
                kind: Kind::AppImage("/h/a-1.AppImage".into()),
                name: "a".into(),
                comment: None,
                icon: None,
                categories: vec![],
                terminal: false,
                workdir: None,
            },
            vec![],
        );
        d.set_path(PickTarget::NewVersion, "/h/a-2.AppImage".into());
        d
    }

    /// Messages only; the returned tasks are never run, so no file is touched.
    fn idle_app(d: Draft) -> AppModel {
        let mut app = AppModel::start(cosmic::Core::default(), None).0;
        app.busy = false;
        app.dialog = Some(Dialog::Form(Box::new(d)));
        app
    }

    #[test]
    fn a_setting_that_cannot_be_written_holds_and_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let config = cosmic_config::Config::with_custom_path("test", 1, dir.path().into()).unwrap();
        let folder = dir.path().join("cosmic/test/v1");
        let mode = |m| std::fs::set_permissions(&folder, PermissionsExt::from_mode(m)).unwrap();
        let mut app = AppModel::start(cosmic::Core::default(), Some(config)).0;
        assert_eq!(app.update(Message::SetShowHidden(true)).units(), 0);
        assert!(folder.join("show_hidden").exists());

        mode(0o555);
        let told = app.update(Message::SetShowHidden(false)).units();
        mode(0o755);
        assert!(told > 0, "a toast");
        assert!(!app.config.show_hidden, "holds until the end");
    }

    /// "Alte löschen" is running: closing the dialog would look like it was stopped.
    #[test]
    fn a_running_replacement_cannot_be_dismissed() {
        let mut d = new_version();
        d.replace.as_mut().unwrap().quick = true;
        let mut app = idle_app(d);
        let _ = app.update(Message::ReplaceProbed(
            "/h/a-2.AppImage".into(),
            ReplaceProbe {
                placing: appimage::Placing {
                    fixed: false,
                    default: appimage::Placement::Move,
                },
                old_deletable: true,
                old_stays: false,
                over_old: false,
            },
        ));
        assert!(!app.busy, "asks first");
        let _ = app.update(Message::ReplaceOld(OldFile::Delete));
        assert!(app.busy);
        let _ = app.on_escape();
        assert!(app.dialog.is_some(), "Esc");
        for m in [Message::CancelReplace, Message::CloseDialog] {
            let _ = app.update(m);
            assert!(app.dialog.is_some());
        }
        let failed = Err(Arc::new(CoreError::NotAppImage));
        let _ = app.update(Message::Replaced(app.form_gen, failed));
        assert!(app.dialog.is_some(), "the error is shown in the form");
        let _ = app.on_escape();
        assert!(app.dialog.is_none());
    }

    #[test]
    fn ctrl_n_and_a_dropped_file_never_replace_an_open_form() {
        let mut d = Draft::new(Type::Program);
        d.name = "typed".into();
        let mut app = idle_app(d);
        for m in [
            Message::OpenNew,
            Message::Dropped(b"file:///h/a.txt".to_vec()),
            Message::DropChecked(Some(Kind::Open("/h/a.txt".into()))),
        ] {
            let _ = app.update(m);
            let Some(Dialog::Form(d)) = &app.dialog else {
                panic!("the form is gone");
            };
            assert_eq!(d.name, "typed");
        }
    }

    #[test]
    fn switching_the_search_off_drops_old_and_late_results() {
        let mut app = idle_app(Draft::new(Type::Program));
        let found = vec![Found {
            old: "/h/a-1.AppImage".into(),
            new: "/h/a-2.AppImage".into(),
            version: Some("2".into()),
        }];
        let running = app.search_gen;
        let _ = app.update(Message::UpdatesFound(running, found.clone()));
        assert_eq!(app.found, found);
        let _ = app.update(Message::SetUpdateSearch(false));
        assert!(app.found.is_empty());
        let _ = app.update(Message::UpdatesFound(running, found));
        assert!(app.found.is_empty(), "a late result");
    }

    #[test]
    fn notices_close_with_the_last_one_and_on_a_filter_click() {
        let (mut app, _) = AppModel::start(cosmic::Core::default(), None);
        app.notices_open = true;
        app.refresh_list();
        assert!(!app.notices_open, "nothing to show");
        app.notices_open = true;
        let _ = app.update(Message::SetFilter(app.filters.active()));
        assert!(!app.notices_open);
    }

    /// Nothing may jump or panic when the banner or the notices come and go.
    #[test]
    fn banner_and_notices_come_and_go_around_the_list() {
        use cosmic::iced::advanced::widget::{
            Id, Operation, operation::Scrollable, operation::scrollable,
        };
        use cosmic::iced::{Rectangle, Vector};
        struct Place(f32, Option<f32>);
        impl Operation for Place {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn scrollable(
                &mut self,
                _: Option<&Id>,
                _: Rectangle,
                _: Rectangle,
                translation: Vector,
                state: &mut dyn Scrollable,
            ) {
                self.0 = translation.y;
                if let Some(y) = self.1 {
                    state.scroll_to(scrollable::AbsoluteOffset {
                        x: None,
                        y: Some(y),
                    });
                }
            }
        }
        let (mut app, _) = AppModel::start(cosmic::Core::default(), None);
        app.rows = (0..80)
            .map(|i| Row {
                app: crate::core::entry::AppEntry {
                    id: format!("{i}"),
                    name: format!("{i}"),
                    comment: None,
                    icon: None,
                    format: crate::core::entry::Format::System,
                    hidden: false,
                    path: format!("/{i}").into(),
                },
                icon: String::new(),
                handle: Default::default(),
                own: true,
                update: None,
                problem: None,
                menu: None,
                desktop: None,
            })
            .collect();
        app.status = Some(DesktopStatus::Missing(None));
        app.refresh_list();
        let mut renderer = list::tests::renderer();
        let mut cache = Some(Cache::new());
        // built like in the running app, which also keeps the state of named widgets
        let mut place = |app: &AppModel, to: Option<f32>| {
            let size = Size::new(900., 600.);
            let old = cache.take().unwrap();
            let mut ui = UserInterface::build(app.view(), size, old, &mut renderer);
            let mut op = Place(-1., to);
            ui.operate(&renderer, &mut op);
            cache = Some(ui.into_cache());
            op.0
        };
        place(&app, Some(900.));
        assert_eq!(place(&app, None), 900.);
        app.rows[70].problem = Some(list::Problem::NotInstalled);
        assert_eq!(place(&app, None), 900., "a first notice");
        app.rows[70].problem = None;
        assert_eq!(place(&app, None), 900., "the last one is gone");
        app.status = Some(DesktopStatus::Ready("/h/Desktop".into()));
        assert_eq!(place(&app, None), 900., "the banner is gone");
        app.status = Some(DesktopStatus::Missing(None));
        app.rows[70].problem = Some(list::Problem::NotInstalled);
        assert_eq!(place(&app, None), 900., "both at once");
    }

    /// The form scrolls, its error must not: below the last field nobody would see it.
    #[test]
    fn a_failed_save_shows_its_error_without_scrolling() {
        use cosmic::iced::Rectangle;
        use cosmic::iced::advanced::widget::{Id, Operation};
        struct Bottom(Option<f32>);
        impl Operation for Bottom {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
                if text == "it failed" {
                    self.0 = Some(bounds.y + bounds.height);
                }
            }
        }
        let mut d = Draft::new(Type::AppImage);
        d.error = Some("it failed".into());
        let app = idle_app(d);
        let mut renderer = list::tests::renderer();
        let size = Size::new(900., 500.);
        let view = app.dialog().unwrap();
        let mut ui = UserInterface::build(view, size, Cache::new(), &mut renderer);
        let mut op = Bottom(None);
        ui.operate(&renderer, &mut op);
        assert!(op.0.is_some_and(|y| y < size.height), "{:?}", op.0);
    }

    /// One frame of the window, built anew like after every message.
    fn frame(app: &AppModel, cache: &mut Cache, now: Instant) -> Vec<u8> {
        let mut renderer = list::tests::renderer();
        let size = Size::new(900., 400.);
        let old = std::mem::take(cache);
        let mut ui = UserInterface::build(app.view(), size, old, &mut renderer);
        let _ = ui.update(
            &[Event::Window(window::Event::RedrawRequested(now))],
            Cursor::Unavailable,
            &mut renderer,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
        let style = Style {
            icon_color: Color::WHITE,
            text_color: Color::WHITE,
            scale_factor: 1.0,
        };
        ui.draw(
            &mut renderer,
            &cosmic::Theme::dark(),
            &style,
            Cursor::Unavailable,
        );
        *cache = ui.into_cache();
        renderer.screenshot(Size::new(900, 400), 1.0, Color::BLACK)
    }

    /// Three own apps, all switched off.
    fn three_apps() -> AppModel {
        let (mut app, _) = AppModel::start(cosmic::Core::default(), None);
        app.rows = (0..3)
            .map(|i| Row {
                app: crate::core::entry::AppEntry {
                    id: format!("{i}"),
                    name: format!("{i}"),
                    comment: None,
                    icon: None,
                    format: crate::core::entry::Format::System,
                    hidden: false,
                    path: format!("/{i}").into(),
                },
                icon: String::new(),
                handle: Default::default(),
                own: true,
                update: None,
                problem: None,
                menu: Some(Managed {
                    path: format!("/h/{i}.desktop").into(),
                    location: integration::Location::Menu,
                    name: format!("{i}"),
                    icon: None,
                    source: None,
                    appimage: false,
                    exec_target: None,
                }),
                desktop: None,
            })
            .collect();
        app.status = Some(DesktopStatus::Ready("/h/Desktop".into()));
        app.busy = false;
        app.refresh_list();
        app
    }

    /// The other rows must not fade while one switch is being written.
    #[test]
    fn a_switch_in_flight_leaves_the_other_rows_as_they_are() {
        let mut app = three_apps();
        let mut cache = Cache::new();
        let now = Instant::now();
        let before = frame(&app, &mut cache, now);
        // the returned task is never run: the change stays in flight
        let _ = app.update(Message::Toggle("0".into(), true));
        assert!(app.busy);
        let during = frame(&app, &mut cache, now);
        let changed: Vec<usize> = (0..400)
            .filter(|y| before[y * 3600..(y + 1) * 3600] != during[y * 3600..(y + 1) * 3600])
            .collect();
        let (Some(first), Some(last)) = (changed.first(), changed.last()) else {
            panic!("the switch itself has to change");
        };
        assert!(
            last - first < 40,
            "more than one row changed: {first} to {last}"
        );
    }

    /// Three messages follow a click, and each builds the list anew.
    #[test]
    fn a_switch_moves_on_in_the_first_frame_of_a_new_list() {
        let mut app = three_apps();
        let mut cache = Cache::new();
        let start = Instant::now();
        frame(&app, &mut cache, start);
        let _ = app.update(Message::Toggle("0".into(), true));
        let mut at = |ms| {
            frame(
                &app,
                &mut cache,
                start + std::time::Duration::from_millis(ms),
            )
        };
        let mut last = at(0);
        for ms in (11..=99).step_by(11) {
            let now = at(ms);
            // the curve starts slowly: less than a shade in the first frames
            assert!(ms < 33 || now != last, "stands still at {ms} ms");
            last = now;
        }
        for ms in (110..=187).step_by(11) {
            last = at(ms);
        }
        assert!(last == at(198), "has arrived");
    }

    /// A tooltip opens: the window is laid out again, and the list loses its rows, without a
    /// new view.
    #[test]
    fn a_moving_switch_goes_on_after_a_layout_without_a_new_view() {
        use cosmic::iced::advanced::{Layout, Shell, layout, widget::Tree};
        let mut app = three_apps();
        let renderer = list::tests::renderer();
        let size = Size::new(900., 400.);
        let limits = layout::Limits::new(Size::ZERO, size);
        let mut tree = Tree::new(app.view());
        let _ = app
            .view()
            .as_widget_mut()
            .layout(&mut tree, &renderer, &limits);
        let mut now = Instant::now();
        let mut redraw = |view: &mut Element<'_, Message>, tree: &mut Tree, node: &layout::Node| {
            now += std::time::Duration::from_millis(11);
            let mut messages = Vec::new();
            let mut shell = Shell::new(&mut messages);
            view.as_widget_mut().update(
                tree,
                &Event::Window(window::Event::RedrawRequested(now)),
                Layout::new(node),
                Cursor::Unavailable,
                &renderer,
                &mut clipboard::Null,
                &mut shell,
                &cosmic::iced::Rectangle::with_size(size),
            );
            shell.redraw_request() == window::RedrawRequest::NextFrame
        };
        let mut view = app.view();
        tree.diff(&mut view);
        let node = view.as_widget_mut().layout(&mut tree, &renderer, &limits);
        redraw(&mut view, &mut tree, &node);
        assert!(!redraw(&mut view, &mut tree, &node), "at rest");
        drop(view);

        let _ = app.update(Message::Toggle("0".into(), true));
        let mut view = app.view();
        tree.diff(&mut view);
        let node = view.as_widget_mut().layout(&mut tree, &renderer, &limits);
        assert!(redraw(&mut view, &mut tree, &node), "on its way");
        assert!(redraw(&mut view, &mut tree, &node), "on its way");
        let node = view.as_widget_mut().layout(&mut tree, &renderer, &limits);
        assert!(redraw(&mut view, &mut tree, &node), "stuck halfway");
    }

    #[test]
    fn in_parallel_visits_every_item_once() {
        for count in [0, 1, 3, 4, 113] {
            let hits: Vec<_> = (0..count).map(|_| AtomicUsize::new(0)).collect();
            in_parallel(&hits, |h| {
                h.fetch_add(1, Ordering::Relaxed);
            });
            assert!(hits.iter().all(|h| h.load(Ordering::Relaxed) == 1));
        }
    }

    #[test]
    fn ctrl_n_opens_new_and_nothing_else_does() {
        let hit = |c: &str, m| shortcut(&Key::Character(c.into()), m).is_some();
        let ctrl = Modifiers::CTRL;
        assert!(hit("n", ctrl) && hit("N", ctrl), "caps lock");
        assert!(!hit("n", Modifiers::empty()) && !hit("m", ctrl));
        for extra in [Modifiers::SHIFT, Modifiers::ALT, Modifiers::LOGO] {
            assert!(!hit("n", ctrl | extra), "{extra:?}");
        }
        assert!(!hit("n", Modifiers::LOGO));
    }

    #[test]
    fn error_texts_carry_the_useful_detail() {
        let t = error_text(&CoreError::UnsafePath("/h/50%off.sh".into()));
        assert!(t.contains("/h/50%off.sh") && t.contains("rename"), "{t}");
        let t = error_text(&CoreError::UnsafePath("/h/a=b".into()));
        assert!(t.contains("rename"), "{t}");
        let t = error_text(&CoreError::UnsafePath("symlink: /h/a=b".into()));
        assert!(
            !t.contains("rename") && t.contains("symlink: /h/a=b"),
            "{t}"
        );
        let io = io::Error::from(io::ErrorKind::PermissionDenied);
        let reason = io.to_string();
        let t = error_text(&CoreError::Io(io));
        assert!(t.contains(&reason), "{t}");
        assert_eq!(
            error_text(&CoreError::Invalid(String::new())),
            fl!("error-invalid")
        );
        let t = error_text(&CoreError::Kept {
            path: "/apps/A.AppImage".into(),
            reason: Box::new(CoreError::DesktopUnavailable),
        });
        assert!(t.contains("/apps/A.AppImage"), "{t}");
        assert!(t.contains(&fl!("error-desktop-unavailable")), "{t}");
        let t = error_text(&CoreError::Launcher {
            path: "/menu/a.desktop".into(),
            reason: Box::new(CoreError::DesktopUnavailable),
        });
        assert!(t.contains("/menu/a.desktop"), "{t}");
        assert!(t.contains(&fl!("error-desktop-unavailable")), "{t}");
        let t = error_text(&CoreError::Invalid("no entry requested".into()));
        assert!(t.contains("no entry requested"), "{t}");
    }

    #[test]
    fn switched_off_apps_stay_in_the_desktop_tab() {
        let row = |id: &str, on: bool| Row {
            app: crate::core::entry::AppEntry {
                id: id.into(),
                name: id.into(),
                comment: None,
                icon: None,
                format: crate::core::entry::Format::System,
                hidden: false,
                path: format!("/usr/share/applications/{id}").into(),
            },
            icon: String::new(),
            handle: Default::default(),
            own: false,
            update: None,
            problem: None,
            menu: None,
            desktop: on.then(|| Managed {
                path: format!("/h/Desktop/{id}").into(),
                location: integration::Location::Desktop,
                name: id.into(),
                icon: None,
                source: Some(id.into()),
                appimage: false,
                exec_target: None,
            }),
        };
        let rows = [row("a", true), row("b", false), row("c", false)];
        let kept: HashSet<String> = ["b".to_owned()].into();
        let shown = |q: &str| visible_indices(&rows, &kept, q, Filter::OnDesktop, false);
        assert_eq!(
            shown(""),
            [0, 1],
            "switched-off b stays, untouched c does not"
        );
        assert_eq!(shown("a"), [0], "search still filters kept rows");
        assert_eq!(
            visible_indices(&rows, &HashSet::new(), "", Filter::OnDesktop, false),
            [0]
        );
    }
}
