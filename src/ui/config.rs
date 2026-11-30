// SPDX-License-Identifier: GPL-3.0-or-later

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use std::path::PathBuf;

/// The only persisted state. `filter` holds a `Filter::key`; unknown keys mean All.
#[derive(Debug, Default, Clone, CosmicConfigEntry, Eq, PartialEq)]
#[version = 1]
pub struct Config {
    pub appimage_dir: Option<PathBuf>,
    pub show_hidden: bool,
    pub filter: String,
}
