// SPDX-License-Identifier: GPL-3.0-or-later
//! Guards for names, URLs and paths that come from users or from disk.
use super::error::{CoreError, Result};
use std::{
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

/// Accepts a single plain file name; returns it unchanged.
pub fn sanitize_file_name(name: &str) -> Result<String> {
    let bad = name.is_empty()
        || name == "."
        || name == ".."
        || name.starts_with(['.', '-'])
        || name.contains('/')
        || name.chars().any(char::is_control) // includes \0
        || name.len() > 255;
    if bad {
        return Err(CoreError::UnsafePath(name.to_owned()));
    }
    Ok(name.to_owned())
}

/// Like `sanitize_file_name`, and the name must end in `.appimage` (any case).
/// `%` and `=` become `_`: COSMIC would read them as field codes in `Exec` (see `build_exec`).
pub fn appimage_file_name(name: &str) -> Result<String> {
    let name = sanitize_file_name(name)?.replace(['%', '='], "_");
    if name.to_ascii_lowercase().ends_with(".appimage") {
        Ok(name)
    } else {
        Err(CoreError::NotAppImage)
    }
}

/// ASCII slug for generated file names; `"eintrag"` when nothing is left.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            '-'
        };
        if c != '-' || !(out.is_empty() || out.ends_with('-')) {
            out.push(c);
        }
    }
    out.truncate(64);
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "eintrag".to_owned()
    } else {
        out.to_owned()
    }
}

/// Only plain `http(s)` URLs with a host; no whitespace or control chars.
pub fn validate_url(url: &str) -> Result<String> {
    let invalid = || CoreError::Invalid(format!("url: {url}"));
    if url.chars().count() > 2048 || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(invalid());
    }
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .ok_or_else(invalid)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let hostport = authority.rsplit('@').next().unwrap_or_default();
    let host = match hostport.strip_prefix('[') {
        // bracketed IPv6: the port may only follow the closing `]`
        Some(r) => r.split(']').next().unwrap_or_default(),
        None => hostport.split(':').next().unwrap_or_default(),
    };
    if host.is_empty() {
        return Err(invalid());
    }
    Ok(url.to_owned())
}

/// Canonical `path`, which must lie inside the canonical `dir`.
/// A not-yet-existing `path` is resolved via its parent (needed for move targets).
pub fn ensure_inside(dir: &Path, path: &Path) -> Result<PathBuf> {
    let dir = dir.canonicalize()?;
    let unsafe_path = || CoreError::UnsafePath(path.display().to_string());
    let resolved = match path.canonicalize() {
        Ok(p) => p,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            // A dangling symlink exists but points nowhere: never treat it as "new".
            if path.symlink_metadata().is_ok() {
                return Err(unsafe_path());
            }
            let name = match path.components().next_back() {
                Some(Component::Normal(n)) => n,
                _ => return Err(unsafe_path()),
            };
            let parent = path.parent().ok_or_else(unsafe_path)?;
            // An empty parent means the current directory.
            let parent = if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            };
            parent.canonicalize()?.join(name)
        }
        Err(e) => return Err(e.into()),
    };
    if resolved.starts_with(&dir) {
        Ok(resolved)
    } else {
        Err(unsafe_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn sanitize_rejects() {
        for n in [
            "",
            ".",
            "..",
            "../x.AppImage",
            "a/b",
            "a\0b",
            "a\nb",
            ".hidden",
            "-rf",
        ] {
            assert!(sanitize_file_name(n).is_err(), "{n:?}");
        }
        assert!(sanitize_file_name(&"a".repeat(256)).is_err());
        assert!(sanitize_file_name(&"ä".repeat(128)).is_err()); // 256 bytes
        assert_eq!(sanitize_file_name(&"a".repeat(255)).unwrap().len(), 255);
        assert_eq!(sanitize_file_name("ok name").unwrap(), "ok name");
    }

    #[test]
    fn appimage_name_ok() {
        assert!(appimage_file_name("Krita 5.2.AppImage").is_ok());
        assert!(appimage_file_name("Ünïcode.appimage").is_ok());
        assert!(appimage_file_name("x.exe").is_err());
        assert!(appimage_file_name("../x.AppImage").is_err());
        assert_eq!(
            appimage_file_name("a%b=c.AppImage").unwrap(),
            "a_b_c.AppImage"
        );
    }

    #[test]
    fn slug_cases() {
        assert_eq!(slug("Mein Skript!"), "mein-skript");
        assert_eq!(slug("中文"), "eintrag");
        assert_eq!(slug(""), "eintrag");
        assert_eq!(slug("--A__b--"), "a-b");
        let s = slug(&"a".repeat(100));
        assert_eq!(s.len(), 64);
        assert!(!slug(&format!("{}-b", "a".repeat(63))).ends_with('-'));
    }

    #[test]
    fn url_cases() {
        assert!(validate_url("https://example.org/a?b=c").is_ok());
        assert!(validate_url("HTTP://x.de").is_ok());
        assert!(validate_url("https://user@example.org:8443/p").is_ok());
        assert!(validate_url("http://[::1]:8080/").is_ok());
        for u in [
            "javascript:alert(1)",
            "file:///etc",
            "https://",
            "https:///path",
            "https://a b",
            "https://a\u{7}b",
            "https://@",
            "http://@/x",
            "https://:80/",
            "https://user@/",
            "http://[]:80/",
        ] {
            assert!(validate_url(u).is_err(), "{u:?}");
        }
        assert!(validate_url(&format!("https://a.de/{}", "x".repeat(2048))).is_err());
    }

    #[test]
    fn ensure_inside_blocks_symlink_escape() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("dir");
        let outside = t.path().join("outside");
        std::fs::create_dir(&dir).unwrap();
        std::fs::create_dir(&outside).unwrap();
        symlink(&outside, dir.join("link")).unwrap();
        assert!(matches!(
            ensure_inside(&dir, &dir.join("link/x")),
            Err(CoreError::UnsafePath(_))
        ));
        // dangling symlink as last component
        symlink(outside.join("nope"), dir.join("dangling")).unwrap();
        assert!(matches!(
            ensure_inside(&dir, &dir.join("dangling")),
            Err(CoreError::UnsafePath(_))
        ));
        // `..` escape
        assert!(ensure_inside(&dir, &dir.join("../outside")).is_err());
    }

    #[test]
    fn ensure_inside_allows_new_and_existing() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().canonicalize().unwrap();
        std::fs::write(dir.join("a"), b"").unwrap();
        assert_eq!(ensure_inside(&dir, &dir.join("a")).unwrap(), dir.join("a"));
        assert_eq!(
            ensure_inside(&dir, &dir.join("new")).unwrap(),
            dir.join("new")
        );
        assert!(matches!(
            ensure_inside(&dir, &dir.join("missing/new")),
            Err(CoreError::Io(_))
        ));
        assert!(matches!(
            ensure_inside(&dir, &dir.join("new/..")),
            Err(CoreError::Io(_) | CoreError::UnsafePath(_))
        ));
    }
}
