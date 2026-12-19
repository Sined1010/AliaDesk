// SPDX-License-Identifier: GPL-3.0-or-later
//! Read a Type 2 AppImage through its already checked descriptor. Archive paths
//! are only looked up inside SquashFS and never used as host file names.
use super::{
    fsops::{Overwrite, ensure_dir, write_atomic},
    paths::XdgDirs,
};
use squashfs_reader::FileSystem;
use std::{
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Seek, SeekFrom},
    os::unix::fs::FileExt,
};

const LIMIT: u64 = 2 * 1024 * 1024;

struct Payload<'a> {
    file: &'a File,
    start: u64,
    len: u64,
    pos: u64,
}

impl Read for Payload<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.len.saturating_sub(self.pos).min(buf.len() as u64) as usize;
        if n == 0 {
            return Ok(0);
        }
        let count = self.file.read_at(&mut buf[..n], self.start + self.pos)?;
        self.pos += count as u64;
        Ok(count)
    }
}

impl Seek for Payload<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.pos = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

// Type 2 runtimes end with the ELF section header table.
fn payload(file: &File) -> Option<Payload<'_>> {
    let mut h = [0; 64];
    file.read_exact_at(&mut h, 0).ok()?;
    if &h[..4] != b"\x7fELF" || &h[8..11] != b"AI\x02" || h[5] != 1 {
        return None;
    }
    let (offset, i) = match h[4] {
        1 => (u32::from_le_bytes(h[32..36].try_into().ok()?) as u64, 46),
        2 => (u64::from_le_bytes(h[40..48].try_into().ok()?), 58),
        _ => return None,
    };
    let word = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]) as u64;
    let start = offset.checked_add(word(i) * word(i + 2))?;
    let len = file.metadata().ok()?.len().checked_sub(start)?;
    let mut sb = [0; 96];
    file.read_exact_at(&mut sb, start).ok()?;
    let log = u16::from_le_bytes([sb[22], sb[23]]);
    if &sb[..4] != b"hsqs"
        || !(12..=20).contains(&log)
        || sb[12..16] != (1u32 << log).to_le_bytes()
        || sb[28..32] != [4, 0, 0, 0]
    {
        return None;
    }
    Some(Payload {
        file,
        start,
        len,
        pos: 0,
    })
}

fn extract(file: &File) -> Option<Vec<u8>> {
    let fs = FileSystem::from_read(payload(file)?).ok()?;
    let read = |name: &str| {
        let mut meta = fs.metadata(name).ok()?;
        for _ in 0..4 {
            let Some(target) = meta.target() else { break };
            meta = fs.metadata(target.trim_start_matches("./")).ok()?;
        }
        if !(24..=LIMIT).contains(&meta.len()) {
            return None;
        }
        let mut bytes = Vec::new();
        fs.open_from_metadata(&meta)
            .ok()?
            .take(LIMIT)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() as u64 == meta.len() && is_png(&bytes)).then_some(bytes)
    };
    read(".DirIcon").or_else(|| {
        fs.read_dir("/")
            .ok()?
            .take(256)
            .flatten()
            .filter(|e| e.name().to_ascii_lowercase().ends_with(".png"))
            .take(8)
            .find_map(|e| read(e.name()))
    })
}

pub(super) fn is_png(data: &[u8]) -> bool {
    let mut decoder = png::Decoder::new(io::Cursor::new(data));
    decoder.set_limits(png::Limits {
        bytes: 16 * 1024 * 1024,
    });
    let Ok(mut reader) = decoder.read_info() else {
        return false;
    };
    let (width, height) = reader.info().size();
    if width > 2048 || height > 2048 || reader.info().animation_control.is_some() {
        return false;
    }
    let Some(size) = reader
        .output_buffer_size()
        .filter(|n| *n <= 16 * 1024 * 1024)
    else {
        return false;
    };
    reader.next_frame(&mut vec![0; size]).is_ok() && reader.finish().is_ok()
}

pub(crate) fn preview(path: &std::path::Path) -> Option<Vec<u8>> {
    let (file, _) = super::fsops::open_checked(path).ok()?;
    std::panic::catch_unwind(|| extract(&file)).ok()?
}

pub(super) fn save(file: &File, dirs: &XdgDirs) -> Option<String> {
    // A bad archive must not abort the import.
    let bytes = std::panic::catch_unwind(|| extract(file)).ok()??;
    let dir = ensure_dir(&dirs.data_home.join("aliadesk-icons"), &dirs.home).ok()?;
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let path = dir.join(format!("{:016x}.png", hash.finish()));
    if write_atomic(&path, &bytes, 0o644, Overwrite::Never).is_err() {
        let (existing, meta) = super::fsops::open_checked(&path).ok()?;
        if meta.len() != bytes.len() as u64 {
            return None;
        }
        let mut saved = Vec::new();
        existing.take(LIMIT + 1).read_to_end(&mut saved).ok()?;
        if saved != bytes {
            return None;
        }
    }
    path.to_str().map(str::to_owned)
}
