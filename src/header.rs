// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Parsed HWP FileHeader (256 bytes total)
#[derive(Debug)]
pub struct FileHeader {
    pub signature: String,
    pub version: HwpVersion,
    pub flags: FileFlags,
}

#[derive(Debug)]
pub struct HwpVersion {
    pub major: u8,
    pub minor: u8,
    pub patch: u8,
    pub revision: u8,
}

impl std::fmt::Display for HwpVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}.{}.{}.{}",
            self.major, self.minor, self.patch, self.revision
        )
    }
}

#[derive(Debug)]
pub struct FileFlags {
    pub compressed: bool,
    pub encrypted: bool,
    pub distribution: bool,
    pub script: bool,
    pub drm: bool,
    pub xml_template: bool,
    pub history: bool,
    pub digital_signature: bool,
}

impl FileHeader {
    pub fn parse(data: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        if data.len() < 256 {
            return Err("FileHeader must be 256 bytes".into());
        }

        // First 32 bytes: signature
        let sig_bytes = &data[0..32];
        let sig_end = sig_bytes.iter().position(|&b| b == 0).unwrap_or(32);
        let signature = String::from_utf8_lossy(&sig_bytes[..sig_end]).to_string();

        // Bytes 32-35: version (0xMMnnPPrr)
        let ver = u32::from_le_bytes([data[32], data[33], data[34], data[35]]);
        let version = HwpVersion {
            major: ((ver >> 24) & 0xFF) as u8,
            minor: ((ver >> 16) & 0xFF) as u8,
            patch: ((ver >> 8) & 0xFF) as u8,
            revision: (ver & 0xFF) as u8,
        };

        // Bytes 36-39: properties flags
        let props = u32::from_le_bytes([data[36], data[37], data[38], data[39]]);
        let flags = FileFlags {
            compressed: (props & (1 << 0)) != 0,
            encrypted: (props & (1 << 1)) != 0,
            distribution: (props & (1 << 2)) != 0,
            script: (props & (1 << 3)) != 0,
            drm: (props & (1 << 4)) != 0,
            xml_template: (props & (1 << 5)) != 0,
            history: (props & (1 << 6)) != 0,
            digital_signature: (props & (1 << 7)) != 0,
        };

        Ok(FileHeader {
            signature,
            version,
            flags,
        })
    }
}
