// SPDX-License-Identifier: GPL-3.0-or-later

mod app;
pub mod config;
pub mod i18n;
mod list;
mod manage_dialog;
mod new_dialog;
mod settings;

/// Starts the window and runs the event loop.
pub fn run() -> cosmic::iced::Result {
    i18n::init(&i18n_embed::DesktopLanguageRequester::requested_languages());
    let settings = cosmic::app::Settings::default().size_limits(
        cosmic::iced::Limits::NONE
            .min_width(360.0)
            .min_height(180.0),
    );
    cosmic::app::run::<app::AppModel>(settings, ())
}
