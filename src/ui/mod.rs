// SPDX-License-Identifier: GPL-3.0-or-later

mod app;
pub mod config;
mod dialog_buttons;
mod filter_bar;
pub mod i18n;
mod list;
mod manage_dialog;
mod new_dialog;
mod settings;
mod switch;
mod update_dialog;
mod wheel;

const SWITCH_TIME: std::time::Duration = std::time::Duration::from_millis(170);

/// Starts the window and runs the event loop.
pub fn run() -> cosmic::iced::Result {
    i18n::init(&i18n_embed::DesktopLanguageRequester::requested_languages());
    let settings = cosmic::app::Settings::default().size_limits(
        cosmic::iced::Limits::NONE
            .min_width(360.0)
            .min_height(180.0),
    );
    cosmic::app::run_single_instance::<app::AppModel>(settings, app::Flags)
}
