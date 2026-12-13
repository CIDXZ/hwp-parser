// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use cfb::CompoundFile;
use std::io::{Cursor, Read, Seek};

pub struct HwpOleReader {
    pub file_header: Vec<u8>,
    pub doc_info: Vec<u8>,
    pub body_sections: Vec<Vec<u8>>,
    pub bin_data: Vec<(String, Vec<u8>)>, // (stream name, raw data) from BinData storage, sorted by name
    pub is_compressed: bool,
}

impl HwpOleReader {
    /// Raw data of the BinData stream with this storage id (BIN0001 = 1).
    pub fn bin_stream(&self, storage_id: u16) -> Option<&[u8]> {
        self.bin_data
            .iter()
            .find(|(name, _)| name.get(3..7).and_then(|h| u16::from_str_radix(h, 16).ok()) == Some(storage_id))
            .map(|(_, d)| d.as_slice())
    }

    /// Open an HWP file from a filesystem path (CLI usage).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open<P: AsRef<std::path::Path>>(path: P) -> Result<Self, Box<dyn std::error::Error>> {
        let file = std::fs::File::open(path)?;
        let cfb = CompoundFile::open(file)?;
        Self::from_cfb(cfb, true)
    }

    /// Parse an HWP file from in-memory bytes (WASM usage).
    pub fn from_bytes(data: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        Self::from_bytes_with(data, true)
    }

    /// Like `from_bytes`. With `load_bin_data` false, BinData streams are
    /// listed but not read, so `bin_data` holds names with empty data.
    pub fn from_bytes_with(data: &[u8], load_bin_data: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let cursor = Cursor::new(data);
        let cfb = CompoundFile::open(cursor)?;
        Self::from_cfb(cfb, load_bin_data)
    }

    fn from_cfb<R: Read + Seek>(mut cfb: CompoundFile<R>, load_bin_data: bool) -> Result<Self, Box<dyn std::error::Error>> {
        // Read FileHeader (always uncompressed, 256 bytes)
        let file_header = Self::read_stream(&mut cfb, "/FileHeader")?;

        // Parse compression flag from FileHeader
        // Offset 36: DWORD properties, bit 0 = compressed
        let is_compressed = if file_header.len() >= 40 {
            let props = u32::from_le_bytes([
                file_header[36],
                file_header[37],
                file_header[38],
                file_header[39],
            ]);
            (props & 0x01) != 0
        } else {
            false
        };

        // Read DocInfo stream
        let doc_info_raw = Self::read_stream(&mut cfb, "/DocInfo")?;
        let doc_info = if is_compressed {
            Self::decompress(&doc_info_raw)?
        } else {
            doc_info_raw
        };

        // Read BodyText sections
        let mut body_sections = Vec::new();
        let mut section_idx = 0;
        loop {
            let path = format!("/BodyText/Section{}", section_idx);
            match Self::read_stream(&mut cfb, &path) {
                Ok(raw) => {
                    let data = if is_compressed {
                        Self::decompress(&raw)?
                    } else {
                        raw
                    };
                    body_sections.push(data);
                    section_idx += 1;
                }
                Err(_) => break,
            }
        }

        // Read BinData streams (images, OLE objects). Streams are named
        // BIN + 4 hex digits + any extension (BIN0003.WMF), so list the
        // storage instead of guessing names.
        let mut names: Vec<String> = match cfb.read_storage("/BinData") {
            Ok(entries) => entries.filter(|e| e.is_stream()).map(|e| e.name().to_string()).collect(),
            Err(_) => Vec::new(),
        };
        names.sort_unstable();
        let mut bin_data = Vec::new();
        for name in names {
            if !load_bin_data {
                bin_data.push((name, Vec::new()));
            } else if let Ok(raw) = Self::read_stream(&mut cfb, &format!("/BinData/{}", name)) {
                bin_data.push((name, raw));
            }
        }

        Ok(HwpOleReader {
            file_header,
            doc_info,
            body_sections,
            bin_data,
            is_compressed,
        })
    }

    fn read_stream<R: Read + Seek>(
        cfb: &mut CompoundFile<R>,
        path: &str,
    ) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut stream = cfb.open_stream(path)?;
        let mut data = Vec::new();
        stream.read_to_end(&mut data)?;
        Ok(data)
    }

    fn decompress(data: &[u8]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        use flate2::read::DeflateDecoder;
        let mut decoder = DeflateDecoder::new(Cursor::new(data));
        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed)?;
        Ok(decompressed)
    }
}
