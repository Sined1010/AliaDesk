// SPDX-License-Identifier: GPL-3.0-or-later
//! XDG directory model. Only `from_env` touches the environment.
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XdgDirs {
    pub home: PathBuf,
    pub data_home: PathBuf,
    pub config_home: PathBuf,
    pub data_dirs: Vec<PathBuf>,
    pub extra_app_dirs: Vec<PathBuf>,
    pub desktop: Option<PathBuf>,
    /// Names of the running desktop (`XDG_CURRENT_DESKTOP`); empty if unknown.
    pub desktops: Vec<String>,
}

/// Absolute, non-empty path from an XDG variable; the spec calls anything else invalid.
fn absolute_env(name: &str) -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os(name)?);
    p.is_absolute().then_some(p)
}

/// The parts of a `:` separated list.
fn names(list: &str) -> Vec<String> {
    let parts = list.split(':').filter(|n| !n.is_empty());
    parts.map(str::to_owned).collect()
}

impl XdgDirs {
    pub fn from_env() -> Self {
        // shortcut: an empty `home` (no home dir known) yields relative user dirs; callers must treat that as "no user dirs", upgrade if a headless mode is needed.
        let home = dirs::home_dir().unwrap_or_default();
        let data_home = absolute_env("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
        let config_home = absolute_env("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let data_dirs = match std::env::var_os("XDG_DATA_DIRS").filter(|v| !v.is_empty()) {
            Some(v) => std::env::split_paths(&v)
                .filter(|p| p.is_absolute())
                .collect(),
            None => vec!["/usr/local/share".into(), "/usr/share".into()],
        };
        let extra_app_dirs = vec![
            "/var/lib/flatpak/exports/share/applications".into(),
            home.join(".local/share/flatpak/exports/share/applications"),
            "/var/lib/snapd/desktop/applications".into(),
        ];
        Self {
            desktop: dirs::desktop_dir(),
            home,
            data_home,
            config_home,
            data_dirs,
            extra_app_dirs,
            desktops: names(&desktops),
        }
    }

    /// Search order: user menu dir, system data dirs, extras; duplicates dropped.
    pub fn app_dirs(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        let all = std::iter::once(self.menu_dir())
            .chain(self.data_dirs.iter().map(|d| d.join("applications")))
            .chain(self.extra_app_dirs.iter().cloned());
        for d in all {
            if !out.contains(&d) {
                out.push(d);
            }
        }
        out
    }

    pub fn menu_dir(&self) -> PathBuf {
        self.data_home.join("applications")
    }
}

/// The system's download folder. `None` if there is none.
pub fn download_dir(home: &Path) -> Option<PathBuf> {
    unless_home(dirs::download_dir(), home)
}

/// A user folder set to the home folder is switched off (xdg-user-dirs).
fn unless_home(dir: Option<PathBuf>, home: &Path) -> Option<PathBuf> {
    dir.filter(|d| d != home)
}

/// Desktop file ID: path relative to `app_dir` with `/` replaced by `-`.
pub fn desktop_file_id(app_dir: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(app_dir).ok()?.to_str()?;
    Some(rel.replace('/', "-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_names_are_split() {
        assert_eq!(names("COSMIC"), ["COSMIC"]);
        assert_eq!(names("pop:COSMIC"), ["pop", "COSMIC"]);
        assert!(names("").is_empty());
    }

    #[test]
    fn app_dirs_order_and_dedup() {
        let x = XdgDirs {
            home: "/h".into(),
            data_home: "/h/.local/share".into(),
            config_home: "/h/.config".into(),
            data_dirs: vec![
                "/usr/share".into(),
                "/h/.local/share".into(),
                "/usr/share".into(),
            ],
            extra_app_dirs: vec!["/usr/share/applications".into(), "/x/applications".into()],
            desktop: None,
            desktops: vec![],
        };
        let want: Vec<PathBuf> = [
            "/h/.local/share/applications",
            "/usr/share/applications",
            "/x/applications",
        ]
        .into_iter()
        .map(Into::into)
        .collect();
        assert_eq!(x.app_dirs(), want);
        assert_eq!(x.menu_dir(), PathBuf::from("/h/.local/share/applications"));
    }

    /// `XDG_DOWNLOAD_DIR="$HOME/"` is how the folder is switched off.
    #[test]
    fn download_dir_equal_to_home_counts_as_none() {
        let home = Path::new("/h");
        let dir = |p: &str| unless_home(Some(p.into()), home);
        assert_eq!(dir("/h/Downloads"), Some("/h/Downloads".into()));
        assert_eq!(dir("/h/"), None);
        assert_eq!(unless_home(None, home), None);
    }

    #[test]
    fn desktop_file_id_subdir() {
        let d = Path::new("/usr/share/applications");
        assert_eq!(
            desktop_file_id(d, &d.join("kde/foo.desktop")).as_deref(),
            Some("kde-foo.desktop")
        );
        assert_eq!(
            desktop_file_id(d, &d.join("a.desktop")).as_deref(),
            Some("a.desktop")
        );
        assert_eq!(desktop_file_id(d, Path::new("/other/a.desktop")), None);
    }
}
