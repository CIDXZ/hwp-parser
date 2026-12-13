// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Minimal read-only ZIP reader, enough for HWPX packages.
//!
//! Supports stored and deflated entries found through the central
//! directory. ZIP64, encryption and multi-disk archives are not supported;
//! HWPX files never use them in practice.

use std::io::Read;

/// Upper bound for one decompressed entry, so a crafted file cannot make us
/// allocate without limit.
const MAX_ENTRY_SIZE: u64 = 512 * 1024 * 1024;

struct Entry {
    name: String,
    method: u16,
    flags: u16,
    compressed_size: usize,
    uncompressed_size: usize,
    local_offset: usize,
}

pub struct ZipArchive<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

fn u16_at(d: &[u8], off: usize) -> Option<u16> {
    d.get(off..off + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], off: usize) -> Option<u32> {
    d.get(off..off + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl<'a> ZipArchive<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, String> {
        // End of central directory record: 22 bytes plus a comment of up to
        // 65535 bytes, so search backwards over that window.
        if data.len() < 22 {
            return Err("ZIP: file too small".into());
        }
        let min = data.len().saturating_sub(22 + 65535);
        let mut eocd = None;
        let mut i = data.len() - 22;
        loop {
            if u32_at(data, i) == Some(0x0605_4b50) {
                eocd = Some(i);
                break;
            }
            if i == min {
                break;
            }
            i -= 1;
        }
        let eocd = eocd.ok_or("ZIP: end of central directory not found")?;
        let count = u16_at(data, eocd + 10).unwrap_or(0) as usize;
        let cd_offset = u32_at(data, eocd + 16).unwrap_or(0) as usize;

        let mut entries = Vec::with_capacity(count);
        let mut p = cd_offset;
        for _ in 0..count {
            if u32_at(data, p) != Some(0x0201_4b50) {
                return Err("ZIP: bad central directory entry".into());
            }
            let flags = u16_at(data, p + 8).unwrap_or(0);
            let method = u16_at(data, p + 10).unwrap_or(0);
            let compressed_size = u32_at(data, p + 20).unwrap_or(0) as usize;
            let uncompressed_size = u32_at(data, p + 24).unwrap_or(0) as usize;
            let name_len = u16_at(data, p + 28).unwrap_or(0) as usize;
            let extra_len = u16_at(data, p + 30).unwrap_or(0) as usize;
            let comment_len = u16_at(data, p + 32).unwrap_or(0) as usize;
            let local_offset = u32_at(data, p + 42).unwrap_or(0) as usize;
            let name_bytes = data.get(p + 46..p + 46 + name_len).ok_or("ZIP: truncated entry name")?;
            let name = String::from_utf8_lossy(name_bytes).into_owned();
            entries.push(Entry { name, method, flags, compressed_size, uncompressed_size, local_offset });
            p += 46 + name_len + extra_len + comment_len;
        }
        Ok(ZipArchive { data, entries })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }

    pub fn contains(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    fn find(&self, name: &str) -> Option<&Entry> {
        let name = name.trim_start_matches('/');
        self.entries
            .iter()
            .find(|e| e.name == name)
            .or_else(|| self.entries.iter().find(|e| e.name.eq_ignore_ascii_case(name)))
    }

    /// Read and decompress one entry by name.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let e = self.find(name).ok_or_else(|| format!("ZIP: no entry {}", name))?;
        if e.flags & 1 != 0 {
            return Err("Encrypted documents are not supported".into());
        }
        let lo = e.local_offset;
        if u32_at(self.data, lo) != Some(0x0403_4b50) {
            return Err(format!("ZIP: bad local header for {}", e.name));
        }
        let name_len = u16_at(self.data, lo + 26).unwrap_or(0) as usize;
        let extra_len = u16_at(self.data, lo + 28).unwrap_or(0) as usize;
        let start = lo + 30 + name_len + extra_len;
        let raw = self
            .data
            .get(start..start.saturating_add(e.compressed_size))
            .ok_or_else(|| format!("ZIP: truncated data for {}", e.name))?;
        match e.method {
            0 => Ok(raw.to_vec()),
            8 => {
                // Inflate in one go into a buffer of the size the directory
                // promises; fall back to streaming if that size is wrong.
                let expected = e.uncompressed_size;
                if expected > 0 && (expected as u64) <= MAX_ENTRY_SIZE {
                    let mut out = Vec::with_capacity(expected);
                    let mut d = flate2::Decompress::new(false);
                    if let Ok(flate2::Status::StreamEnd) = d.decompress_vec(raw, &mut out, flate2::FlushDecompress::Finish) {
                        return Ok(out);
                    }
                }
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(raw)
                    .take(MAX_ENTRY_SIZE)
                    .read_to_end(&mut out)
                    .map_err(|err| format!("ZIP: inflate {}: {}", e.name, err))?;
                Ok(out)
            }
            m => Err(format!("ZIP: unsupported compression method {} for {}", m, e.name)),
        }
    }

    pub fn read_string(&self, name: &str) -> Result<String, String> {
        let mut bytes = self.read(name)?;
        if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            bytes.drain(..3);
        }
        Ok(match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
        })
    }
}
