// SPDX-License-Identifier: GPL-3.0-or-later
//! Plain data types shared by generator, scanner and UI.
use std::path::PathBuf;

pub const MANAGED_KEY: &str = "X-AliaDesk-Managed";
pub const APPIMAGE_KEY: &str = "X-AliaDesk-AppImage-Managed";
pub const SOURCE_KEY: &str = "X-AliaDesk-Source";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    System,
    Flatpak,
    Snap,
    AppImage,
    User,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub comment: Option<String>,
    pub icon: Option<String>,
    pub format: Format,
    pub hidden: bool,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    AppImage(PathBuf),
    Executable(PathBuf),
    Open(PathBuf),
    Url(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEntry {
    pub kind: Kind,
    pub name: String,
    pub comment: Option<String>,
    pub icon: Option<String>,
    pub categories: Vec<String>,
    pub terminal: bool,
    pub workdir: Option<PathBuf>,
}
