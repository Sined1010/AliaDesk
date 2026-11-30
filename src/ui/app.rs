// SPDX-License-Identifier: GPL-3.0-or-later

use crate::fl;
use cosmic::prelude::*;

/// Application state; empty until the list page arrives.
pub struct AppModel {
    core: cosmic::Core,
}

#[derive(Debug, Clone)]
pub enum Message {}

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
        let mut app = AppModel { core };
        let title = app.update_title();
        (app, title)
    }

    fn view(&self) -> Element<'_, Self::Message> {
        cosmic::widget::text::title1(fl!("app-title")).into()
    }
}

impl AppModel {
    fn update_title(&mut self) -> Task<cosmic::Action<Message>> {
        match self.core.main_window_id() {
            Some(id) => self.set_window_title(fl!("app-title"), id),
            None => Task::none(),
        }
    }
}
