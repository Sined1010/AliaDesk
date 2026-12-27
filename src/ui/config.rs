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
    /// Negative, so that the search is on without a stored value (also after 0.1.0).
    pub skip_update_search: bool,
    /// `None`: the system's download folder.
    pub download_dir: Option<PathBuf>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn update_search_is_on_by_default() {
        assert!(!super::Config::default().skip_update_search);
    }
}
