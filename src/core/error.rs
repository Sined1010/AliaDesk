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
    #[error("desktop folder unavailable")]
    DesktopUnavailable,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub type Result<T> = std::result::Result<T, CoreError>;
