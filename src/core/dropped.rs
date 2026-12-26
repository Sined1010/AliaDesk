// SPDX-License-Identifier: GPL-3.0-or-later
//! A file dragged onto the window: which one it is and which kind of launcher fits.
use super::{appimage::is_appimage, entry::Kind};
use std::{
    ffi::OsStr,
    fs,
    io::Read,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

/// Why a drop is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    NotOne,
    /// A web address, or a file on another computer.
    NotLocal,
    /// Already a launcher.
    Launcher,
}

/// The one local path in a `text/uri-list`.
pub fn path(uri_list: &[u8]) -> Result<PathBuf, Refused> {
    let mut uris = uri_list
        .split(|b| matches!(b, b'\r' | b'\n'))
        .filter(|l| !l.is_empty() && !l.starts_with(b"#"));
    let (Some(uri), None) = (uris.next(), uris.next()) else {
        return Err(Refused::NotOne);
    };
    let rest = uri.strip_prefix(b"file://").ok_or(Refused::NotLocal)?;
    let raw = rest.strip_prefix(b"localhost").unwrap_or(rest);
    if !raw.starts_with(b"/") {
        return Err(Refused::NotLocal);
    }
    let bytes = percent_decode(raw).ok_or(Refused::NotLocal)?;
    // without the slash some file managers put behind a folder
    let path: PathBuf = Path::new(OsStr::from_bytes(&bytes)).components().collect();
    if path.extension().is_some_and(|x| x == "desktop") {
        return Err(Refused::Launcher);
    }
    Ok(path)
}

fn percent_decode(raw: &[u8]) -> Option<Vec<u8>> {
    let hex = |b: &u8| char::from(*b).to_digit(16);
    let mut out = Vec::with_capacity(raw.len());
    let mut rest = raw.iter();
    while let Some(&b) = rest.next() {
        out.push(if b == b'%' {
            u8::try_from(hex(rest.next()?)? * 16 + hex(rest.next()?)?).ok()?
        } else {
            b
        });
    }
    Some(out)
}

/// The launcher that fits: AppImage, program (execute bit and a program inside, since on USB
/// sticks every file has the bit), else file or folder. `None`: nothing there. Reads the
/// first bytes only.
pub fn kind(path: &Path) -> Option<Kind> {
    let meta = fs::metadata(path).ok()?;
    let p = path.to_path_buf();
    if !meta.is_file() {
        return Some(Kind::Open(p));
    }
    if is_appimage(path).unwrap_or(false) {
        return Some(Kind::AppImage(p));
    }
    let mut head = Vec::new();
    let read = fs::File::open(path).and_then(|f| f.take(4).read_to_end(&mut head));
    let program = read.is_ok() && (head == b"\x7fELF" || head.starts_with(b"#!"));
    Some(if program && meta.mode() & 0o111 != 0 {
        Kind::Executable(p)
    } else {
        Kind::Open(p)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn takes_exactly_one_local_file() {
        let ok = |s: &str| path(s.as_bytes()).unwrap();
        assert_eq!(ok("file:///h/a.txt"), Path::new("/h/a.txt"));
        assert_eq!(
            ok("# a comment\r\nfile:///h/Mein%20B%C3%BCro%2525.pdf\r\n"),
            Path::new("/h/Mein Büro%25.pdf")
        );
        assert_eq!(ok("file://localhost/h/Docs/\n").as_os_str(), "/h/Docs");
        let latin1 = path(b"file:///h/%FC").unwrap();
        assert_eq!(latin1.as_os_str(), OsStr::from_bytes(b"/h/\xfc"));

        let no = |s: &str| path(s.as_bytes()).unwrap_err();
        assert_eq!(no("file:///h/a\r\nfile:///h/b\r\n"), Refused::NotOne);
        assert_eq!(no(""), Refused::NotOne);
        assert_eq!(no("https://example.org/a"), Refused::NotLocal);
        assert_eq!(no("file://server/share/a"), Refused::NotLocal);
        assert_eq!(no("file://"), Refused::NotLocal);
        assert_eq!(no("file:///h/%zz"), Refused::NotLocal);
        assert_eq!(no("file:///h/%2"), Refused::NotLocal);
        assert_eq!(no("file:///h/firefox.desktop"), Refused::Launcher);
    }

    /// The execute bit alone says nothing: on USB sticks every file has it.
    #[test]
    fn kind_follows_the_content_and_the_execute_bit() {
        let t = tempfile::tempdir().unwrap();
        let put = |name: &str, data: &[u8], mode| {
            let p = t.path().join(name);
            fs::write(&p, data).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
            p
        };
        let image = put("a", b"\x7fELF\x02\x01\x01\0AI\x02\0\0\0\0\0\0", 0o644);
        assert_eq!(kind(&image), Some(Kind::AppImage(image)));
        for data in [&b"\x7fELF\x02\x01"[..], b"#!/bin/sh\n"] {
            let p = put("program", data, 0o755);
            assert_eq!(kind(&p), Some(Kind::Executable(p.clone())));
            let p = put("no-exec", data, 0o644);
            assert_eq!(kind(&p), Some(Kind::Open(p.clone())));
        }
        for (name, data) in [("a.pdf", &b"%PDF-1.7"[..]), ("empty", b"")] {
            let p = put(name, data, 0o755);
            assert_eq!(kind(&p), Some(Kind::Open(p.clone())));
        }
        let dir = t.path().to_path_buf();
        assert_eq!(kind(&dir), Some(Kind::Open(dir.clone())));
        assert_eq!(kind(&dir.join("gone")), None);
    }
}
