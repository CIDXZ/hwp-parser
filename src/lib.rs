// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

mod caption;
pub mod docinfo;
pub mod header;
pub mod html;
pub mod hwpx;
pub mod model;
pub mod ole;
pub mod record;
mod sanitize;
pub mod section;
pub mod text;
pub mod xml;
pub mod zip;

pub use text::MarkdownOptions;

/// Options for [`parse_with`].
#[derive(Debug, Clone, Copy)]
pub struct ParseOptions {
    /// Decode embedded pictures. When false, `HwpDocument::images` still has
    /// one entry per picture with its MIME type (from the file extension),
    /// but `data` is empty. Skipping this makes text and Markdown extraction
    /// much faster on documents with large pictures.
    pub images: bool,
}

impl Default for ParseOptions {
    fn default() -> Self {
        ParseOptions { images: true }
    }
}

use header::FileHeader;
use ole::HwpOleReader;
use record::parse_records;

/// Parse an .hwp (HWP 5.0) or .hwpx (OWPML) file into the document model.
/// The format is detected from the file's first bytes, not its name.
///
/// Use this if you want to walk the document yourself, or render it more
/// than one way without parsing twice.
pub fn parse(data: &[u8]) -> Result<model::HwpDocument, String> {
    parse_with(data, ParseOptions::default())
}

/// [`parse`] with options, e.g. to skip decoding pictures.
pub fn parse_with(data: &[u8], opts: ParseOptions) -> Result<model::HwpDocument, String> {
    if hwpx::is_zip(data) {
        return hwpx::parse_hwpx(data, opts.images);
    }
    if !data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err("Not an HWP or HWPX file".into());
    }
    parse_hwp(data, opts.images)
}

fn parse_hwp(data: &[u8], load_images: bool) -> Result<model::HwpDocument, String> {
    let reader = HwpOleReader::from_bytes_with(data, load_images).map_err(|e| format!("OLE parse error: {}", e))?;
    let fh = FileHeader::parse(&reader.file_header).map_err(|e| format!("Header error: {}", e))?;

    if fh.flags.encrypted {
        return Err("Encrypted documents are not supported".into());
    }

    let doc_records = parse_records(&reader.doc_info).map_err(|e| format!("DocInfo error: {}", e))?;
    let doc_info = docinfo::parse_doc_info(&doc_records);

    let images = resolve_images(&doc_info, &reader, load_images);

    let mut sections = Vec::new();
    for section_data in &reader.body_sections {
        let section_records = parse_records(section_data).map_err(|e| format!("Section error: {}", e))?;
        sections.push(section::parse_section(&section_records));
    }

    Ok(model::HwpDocument { doc_info, sections, images })
}

/// Convert an .hwp or .hwpx file to a standalone HTML document.
pub fn hwp_to_html(data: &[u8]) -> Result<String, String> {
    Ok(html::render_html(&parse(data)?))
}

/// Convert an .hwp or .hwpx file to plain text. Paragraphs are lines, table rows are
/// tab separated lines, and footnotes are listed after each section.
pub fn hwp_to_text(data: &[u8]) -> Result<String, String> {
    Ok(text::render_text(&parse_with(data, ParseOptions { images: false })?))
}

/// Convert an .hwp or .hwpx file to GitHub flavoured Markdown.
pub fn hwp_to_markdown(data: &[u8], opts: MarkdownOptions) -> Result<String, String> {
    let doc = parse_with(data, ParseOptions { images: opts.embed_images })?;
    Ok(text::render_markdown(&doc, opts))
}

fn resolve_images(doc_info: &model::DocInfo, reader: &HwpOleReader, load: bool) -> Vec<model::ImageData> {
    use flate2::read::DeflateDecoder;
    use std::io::Read as _;

    let mut images = Vec::new();

    for (_i, item) in doc_info.bin_data.iter().enumerate() {
        if item.bin_type != model::BinDataType::Embedding {
            images.push(model::ImageData {
                data: Vec::new(),
                mime_type: String::new(),
            });
            continue;
        }

        let raw = if let Some(raw) = reader.bin_stream(item.storage_id) {
            raw
        } else {
            images.push(model::ImageData {
                data: Vec::new(),
                mime_type: String::new(),
            });
            continue;
        };

        if !load {
            images.push(model::ImageData { data: Vec::new(), mime_type: detect_mime(&[], &item.extension) });
            continue;
        }

        let data = if reader.is_compressed {
            let mut decoder = DeflateDecoder::new(std::io::Cursor::new(raw));
            let mut decompressed = Vec::new();
            match decoder.read_to_end(&mut decompressed) {
                Ok(_) => decompressed,
                Err(_) => raw.to_vec(),
            }
        } else {
            raw.to_vec()
        };

        let mime_type = detect_mime(&data, &item.extension);
        images.push(model::ImageData { data, mime_type });
    }

    images
}

pub(crate) fn detect_mime(data: &[u8], ext: &str) -> String {
    if data.len() >= 8 {
        if data[0..2] == [0x42, 0x4D] { return "image/bmp".to_string(); }
        if data[0..4] == [0x89, 0x50, 0x4E, 0x47] { return "image/png".to_string(); }
        if data[0..2] == [0xFF, 0xD8] { return "image/jpeg".to_string(); }
        if data[0..4] == [0x47, 0x49, 0x46, 0x38] { return "image/gif".to_string(); }
    }
    match ext.to_lowercase().as_str() {
        "bmp" | "tmp" => "image/bmp".to_string(),
        "png" => "image/png".to_string(),
        "jpg" | "jpeg" => "image/jpeg".to_string(),
        "gif" => "image/gif".to_string(),
        _ => "application/octet-stream".to_string(),
    }
}

// WASM bindings
#[cfg(target_arch = "wasm32")]
mod wasm {
    use wasm_bindgen::prelude::*;

    /// Convert an .hwp or .hwpx file to a standalone HTML document.
    #[wasm_bindgen(js_name = "hwpToHtml")]
    pub fn hwp_to_html_wasm(data: &[u8]) -> Result<String, JsValue> {
        super::hwp_to_html(data).map_err(|e| JsValue::from_str(&e))
    }

    /// Convert an .hwp or .hwpx file to plain text.
    #[wasm_bindgen(js_name = "hwpToText")]
    pub fn hwp_to_text_wasm(data: &[u8]) -> Result<String, JsValue> {
        super::hwp_to_text(data).map_err(|e| JsValue::from_str(&e))
    }

    /// Convert an .hwp or .hwpx file to Markdown. Pass `true` as the second argument
    /// to embed pictures as base64 data URIs.
    #[wasm_bindgen(js_name = "hwpToMarkdown")]
    #[allow(non_snake_case)]
    pub fn hwp_to_markdown_wasm(data: &[u8], embedImages: Option<bool>) -> Result<String, JsValue> {
        let opts = super::MarkdownOptions { embed_images: embedImages.unwrap_or(false) };
        super::hwp_to_markdown(data, opts).map_err(|e| JsValue::from_str(&e))
    }
}
