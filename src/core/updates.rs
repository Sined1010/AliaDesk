// SPDX-License-Identifier: GPL-3.0-or-later
//! Finds newer files of our AppImages by their names. Reads folder listings, size, date and
//! the 16 byte header, never the content; nothing is changed.
use super::{
    appimage::{is_appimage, same_path},
    integration::Managed,
};
use std::{
    fs,
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub old: PathBuf,
    pub new: PathBuf,
    /// `None`: same name without a version, but another size and changed later.
    pub version: Option<String>,
}

/// The name without its version (as `#`), and the version for comparing. Everything else in
/// the name must match exactly, so another build or a beta counts as another app.
/// `None`: no AppImage name, or a version too large to compare.
pub fn split_version(file_name: &str) -> Option<(String, Option<Vec<u64>>)> {
    let name = file_name.to_lowercase();
    let stem = without_copy_suffix(name.strip_suffix(".appimage")?);
    if stem.is_empty() {
        return None;
    }
    let Some(at) = version_range(stem) else {
        return Some((stem.to_owned(), None));
    };
    let mut parts = stem[at.clone()]
        .split('.')
        .map(|n| n.parse().ok())
        .collect::<Option<Vec<u64>>>()?;
    while parts.last() == Some(&0) {
        parts.pop(); // 1.2.0 is 1.2
    }
    let before = &stem[..at.start];
    let before = match before.strip_suffix('v') {
        Some(b) if !b.ends_with(|c: char| c.is_alphanumeric()) => b,
        _ => before,
    };
    Some((format!("{before}#{}", &stem[at.end..]), Some(parts)))
}

/// Cuts the ` (1)` a browser adds to a second download.
fn without_copy_suffix(stem: &str) -> &str {
    stem.strip_suffix(')')
        .and_then(|s| s.rsplit_once('('))
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(stem, |(s, _)| s.trim_end())
}

/// The first run of digits with a dot in it that does not continue a word (`x86_64` has none).
fn version_range(stem: &str) -> Option<Range<usize>> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let mut i = 0;
    while i < stem.len() {
        if !stem.is_char_boundary(i) || digits(&stem[i..]) == 0 {
            i += 1;
            continue;
        }
        let mut end = i + digits(&stem[i..]);
        let mut dotted = false;
        while let Some(rest) = stem[end..].strip_prefix('.') {
            let n = digits(rest);
            if n == 0 {
                break;
            }
            end += 1 + n;
            dotted = true;
        }
        let before = &stem[..i];
        let word = before.strip_suffix('v').unwrap_or(before);
        if dotted && !word.ends_with(|c: char| c.is_alphanumeric()) {
            return Some(i..end);
        }
        i = end;
    }
    None
}

/// The newest file for each of our AppImages, looked up in `dirs` and beside the old file,
/// top level only. A version that already has a launcher of ours is not offered.
pub fn find(managed: &[Managed], dirs: &[PathBuf]) -> Vec<Found> {
    let targets: Vec<&Path> = managed
        .iter()
        .filter_map(|m| m.exec_target.as_deref())
        .collect();
    let mut old_files: Vec<&Path> = managed
        .iter()
        .filter(|m| m.appimage && m.source.is_none())
        .filter_map(|m| m.exec_target.as_deref())
        .collect();
    old_files.sort();
    old_files.dedup();
    old_files
        .into_iter()
        .filter_map(|old| newest(old, dirs, &targets))
        .collect()
}

/// A file changed less than this ago may still be downloading; the next search finds it.
const SETTLED: Duration = Duration::from_secs(10);

/// Version first, then the date of the last change.
type Rank = (Option<Vec<u64>>, SystemTime);

fn newest(old: &Path, dirs: &[PathBuf], targets: &[&Path]) -> Option<Found> {
    let (name, version) = split_version(old.file_name()?.to_str()?)?;
    let old_meta = fs::metadata(old).ok();
    let mut best: Option<(Rank, PathBuf)> = None;
    for dir in dirs.iter().map(PathBuf::as_path).chain(old.parent()) {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for path in rd.flatten().map(|e| e.path()) {
            let Some((n, v)) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(split_version)
            else {
                continue;
            };
            let Some(meta) = fs::symlink_metadata(&path).ok().filter(|m| m.is_file()) else {
                continue;
            };
            let changed = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            // a date in the future (wrong clock) counts as settled
            if changed.elapsed().is_ok_and(|age| age < SETTLED) {
                continue;
            }
            let newer = match (&v, &version) {
                (Some(v), Some(old)) => v > old,
                // no version to compare: only a hint
                (None, None) => old_meta.as_ref().is_some_and(|o| {
                    o.len() != meta.len() && o.modified().is_ok_and(|t| changed > t)
                }),
                _ => false,
            };
            let key = (v, changed);
            if n == name
                && newer
                && best.as_ref().is_none_or(|(b, _)| key > *b)
                && !targets.iter().any(|t| same_path(t, &path))
                && is_appimage(&path).unwrap_or(false)
            {
                best = Some((key, path));
            }
        }
    }
    let (_, new) = best?;
    let stem = new.file_name()?.to_str()?.to_lowercase();
    Some(Found {
        old: old.to_owned(),
        version: version_range(&stem).map(|r| stem[r].to_owned()),
        new,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::integration::Location;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn versions_compare_as_numbers() {
        let v = |n: &str| split_version(n).unwrap();
        assert!(v("Joplin-3.10.1.AppImage").1 > v("Joplin-3.9.12.AppImage").1);
        assert_eq!(v("App-1.2.AppImage"), v("app-v1.2.0 (1).appimage"));
        assert_eq!(v("App-1.2(1).AppImage"), v("App-1.2.AppImage"));
        assert_eq!(v("nvim-linux-x86_64.appimage").1, None);
        assert_eq!(
            v("LocalSend-1.19.1-linux-x86-64.AppImage").1,
            Some(vec![1, 19, 1])
        );
        assert_eq!(
            v("audacity-linux-3.7.9-x64-20.04.AppImage").1,
            Some(vec![3, 7, 9])
        );
        assert_eq!(split_version("notes-1.2.txt"), None);
        assert_eq!(split_version("App-99999999999999999999.1.AppImage"), None);
        assert_eq!(split_version(".AppImage"), None);
        // another build, a beta and another app are never the same thing
        for (a, b) in [
            ("Obsidian-1.16.2.AppImage", "Obsidian-1.16.2-arm64.AppImage"),
            (
                "Nextcloud-35.1.0-rc3-x86_64.AppImage",
                "Nextcloud-35.0.7-x86_64.AppImage",
            ),
            (
                "FreeCAD_26.3rc3-Linux-x86_64.AppImage",
                "FreeCAD_26.3-Linux-x86_64.AppImage",
            ),
            ("Tool-1.0.AppImage", "Tools-1.1.AppImage"),
        ] {
            assert_ne!(v(a).0, v(b).0, "{a} / {b}");
        }
    }

    struct Fx(tempfile::TempDir);

    impl Fx {
        fn new() -> Self {
            let f = Fx(tempfile::tempdir().unwrap());
            fs::create_dir_all(f.p("apps")).unwrap();
            fs::create_dir_all(f.p("dl")).unwrap();
            f
        }
        fn p(&self, rel: &str) -> PathBuf {
            self.0.path().join(rel)
        }
        /// An AppImage of this size, changed `age` seconds ago.
        fn image(&self, rel: &str, size: usize, age: u64) -> PathBuf {
            let mut v = b"\x7fELF\x02\x01\x01\0AI\x02".to_vec();
            v.resize(size, 0);
            let p = self.p(rel);
            fs::write(&p, v).unwrap();
            // a minute older than asked: files just written are skipped
            let t = SystemTime::now() - Duration::from_secs(age + 60);
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
            p
        }
        fn find(&self, targets: &[&Path]) -> Vec<Found> {
            let managed: Vec<_> = targets.iter().map(|t| launcher(t)).collect();
            find(&managed, &[self.p("apps"), self.p("dl"), self.p("missing")])
        }
    }

    fn launcher(target: &Path) -> Managed {
        Managed {
            path: "/h/a.desktop".into(),
            location: Location::Menu,
            name: "App".into(),
            icon: None,
            source: None,
            appimage: true,
            exec_target: Some(target.into()),
        }
    }

    #[test]
    fn finds_the_highest_newer_version() {
        let f = Fx::new();
        let old = f.image("apps/App-1.9.AppImage", 64, 0);
        f.image("dl/App-1.10.AppImage", 64, 50);
        let new = f.image("dl/app-1.11.appimage", 64, 90);
        let expected = Found {
            old: old.clone(),
            new,
            version: Some("1.11".into()),
        };
        // menu and desktop entry of the same file: one result
        assert_eq!(f.find(&[&old, &old]), std::slice::from_ref(&expected));
        // also when the old file is gone
        fs::remove_file(&old).unwrap();
        assert_eq!(f.find(&[&old]), [expected]);
    }

    /// `curl` and a running copy write under the final name.
    #[test]
    fn a_file_still_being_written_is_not_offered_yet() {
        let f = Fx::new();
        let old = f.image("apps/App-1.2.AppImage", 64, 0);
        let new = f.image("dl/App-1.3.AppImage", 64, 0);
        let touch = |t| {
            let file = fs::File::options().write(true).open(&new).unwrap();
            file.set_modified(t).unwrap();
        };
        touch(SystemTime::now());
        assert_eq!(f.find(&[&old]), []);
        // a wrong clock must not hide the file for good
        touch(SystemTime::now() + Duration::from_secs(3600));
        assert_eq!(f.find(&[&old]).len(), 1);
    }

    #[test]
    fn searches_beside_the_old_file() {
        let f = Fx::new();
        fs::create_dir(f.p("tools")).unwrap();
        let old = f.image("tools/App-1.2.AppImage", 64, 0);
        let new = f.image("tools/App-1.3.AppImage", 64, 0);
        assert_eq!(f.find(&[&old])[0].new, new);
    }

    #[test]
    fn never_offers_older_equal_or_other_apps() {
        let f = Fx::new();
        let old = f.image("apps/App-1.2.AppImage", 64, 90);
        for n in [
            "App-1.1",
            "App-1.2.0",
            "App-1.3-beta1",
            "App-1.3-arm64",
            "Apps-1.3",
        ] {
            f.image(&format!("dl/{n}.AppImage"), 99, 0);
        }
        assert_eq!(f.find(&[&old]), []);
    }

    #[test]
    fn skips_symlinks_text_files_and_subfolders() {
        let f = Fx::new();
        let old = f.image("apps/App-1.2.AppImage", 64, 0);
        let elsewhere = f.image("App-1.3.AppImage", 64, 0);
        symlink(&elsewhere, f.p("dl/App-1.3.AppImage")).unwrap();
        fs::write(f.p("dl/App-1.4.AppImage"), "not an AppImage at all").unwrap();
        fs::create_dir_all(f.p("dl/sub")).unwrap();
        f.image("dl/sub/App-1.5.AppImage", 64, 0);
        fs::create_dir_all(f.p("dl/App-1.6.AppImage")).unwrap();
        assert_eq!(f.find(&[&old]), []);
    }

    #[test]
    fn skips_a_version_that_has_its_own_launcher() {
        let f = Fx::new();
        let old = f.image("apps/App-1.2.AppImage", 64, 0);
        let new = f.image("apps/App-1.3.AppImage", 64, 0);
        assert_eq!(f.find(&[&old, &new]), []);
    }

    #[test]
    fn same_name_needs_other_size_and_later_change() {
        let f = Fx::new();
        let old = f.image("apps/nvim-x86_64.appimage", 64, 50);
        f.image("dl/nvim-x86_64.appimage", 64, 0);
        assert_eq!(f.find(&[&old]), [], "same size");
        f.image("dl/nvim-x86_64.appimage", 99, 90);
        assert_eq!(f.find(&[&old]), [], "older");
        let new = f.image("dl/nvim-x86_64 (1).appimage", 99, 0);
        let found = f.find(&[&old]);
        assert_eq!(
            found,
            [Found {
                old,
                new,
                version: None
            }]
        );
    }
}
