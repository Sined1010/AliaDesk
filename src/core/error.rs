// SPDX-License-Identifier: GPL-3.0-or-later
use std::{io, path::PathBuf};

/// Core errors. The UI translates by variant; the texts here are for developers.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("target already exists: {0}")]
    Exists(PathBuf),
    #[error("file is not managed by AliaDesk: {0}")]
    NotManaged(PathBuf),
    #[error("unsafe path or program: {0}")]
    UnsafePath(String),
    #[error("not an AppImage")]
    NotAppImage,
    #[error("invalid value: {0}")]
    Invalid(String),
    #[error("the same file")]
    SameFile,
    /// The new AppImage is in place, but not every launcher was switched to it.
    #[error("{reason}; the new version was kept at {}", kept.display())]
    Unfinished {
        kept: PathBuf,
        reason: Box<CoreError>,
    },
    /// It failed after the user's file was moved: this is where it is now.
    #[error("{reason}; the file was kept at {}", path.display())]
    Kept {
        path: PathBuf,
        reason: Box<CoreError>,
    },
    /// This launcher cannot be switched to the new place of its file; nothing was moved.
    #[error("{reason}; the launcher is {}", path.display())]
    Launcher {
        path: PathBuf,
        reason: Box<CoreError>,
    },
    #[error("desktop folder unavailable")]
    DesktopUnavailable,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub type Result<T> = std::result::Result<T, CoreError>;
