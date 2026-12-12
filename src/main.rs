// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use hwp_parser::ole::HwpOleReader;
use hwp_parser::header::FileHeader;
use hwp_parser::record::parse_records;
use hwp_parser::{docinfo, section, model, html};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let hwp_path = match std::env::args().nth(1) {
        Some(p) => p,
        None => {
            eprintln!("Usage: hwp2html <input.hwp> [output.html]");
            std::process::exit(2);
        }
    };

    let output_path = std::env::args().nth(2).unwrap_or_else(|| {
        let stem = std::path::Path::new(&hwp_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        format!("{}.html", stem)
    });

    eprintln!("Opening: {}", hwp_path);

    let reader = HwpOleReader::open(&hwp_path)?;
    let fh = FileHeader::parse(&reader.file_header)?;

    eprintln!("HWP {} (compressed={}, encrypted={})", fh.version, fh.flags.compressed, fh.flags.encrypted);

    if fh.flags.encrypted {
        return Err("Encrypted documents are not supported".into());
    }

    let doc_records = parse_records(&reader.doc_info)?;
    let doc_info = docinfo::parse_doc_info(&doc_records);

    eprintln!(
        "DocInfo: {} fonts, {} char shapes, {} para shapes, {} border fills, {} bin data",
        doc_info.face_names.len(),
        doc_info.char_shapes.len(),
        doc_info.para_shapes.len(),
        doc_info.border_fills.len(),
        doc_info.bin_data.len()
    );

    let images = resolve_images(&doc_info, &reader);

    let mut sections = Vec::new();
    for (i, section_data) in reader.body_sections.iter().enumerate() {
        let section_records = parse_records(section_data)?;
        eprintln!("Section {}: {} records", i, section_records.len());
        let sec = section::parse_section(&section_records);

        let mut para_count = 0;
        let mut table_count = 0;
        for item in &sec.content {
            match item {
                model::ContentItem::Paragraph(_) => para_count += 1,
                model::ContentItem::Picture(p) => {
                    eprintln!("  Picture: bin_data_id={}", p.bin_data_id);
                }
                model::ContentItem::Table(t) => {
                    table_count += 1;
                    eprintln!("  Table: {}x{} with {} cells", t.row_count, t.col_count, t.cells.len());
                }
                model::ContentItem::TextBox(tb) => {
                    eprintln!("  TextBox: {}x{} with {} items", tb.width, tb.height, tb.content.len());
                }
                model::ContentItem::Equation(eq) => {
                    eprintln!("  Equation: {}", &eq.script[..eq.script.len().min(60)]);
                }
                model::ContentItem::Drawing(d) => {
                    eprintln!("  Drawing: {:?}", d.shape_type);
                }
            }
        }
        let pd = &sec.page_def;
        eprintln!(
            "  Page: {:.0}x{:.0}mm, margins L={:.1} R={:.1} T={:.1} B={:.1}mm",
            pd.width as f64 / 7200.0 * 25.4, pd.height as f64 / 7200.0 * 25.4,
            pd.left_margin as f64 / 7200.0 * 25.4, pd.right_margin as f64 / 7200.0 * 25.4,
            pd.top_margin as f64 / 7200.0 * 25.4, pd.bottom_margin as f64 / 7200.0 * 25.4,
        );
        eprintln!("  {} paragraphs, {} tables", para_count, table_count);
        sections.push(sec);
    }

    let document = model::HwpDocument {
        doc_info,
        sections,
        images,
    };

    let html_output = html::render_html(&document);

    std::fs::write(&output_path, &html_output)?;
    eprintln!("\nHTML written to: {} ({} bytes)", output_path, html_output.len());

    Ok(())
}

fn resolve_images(doc_info: &model::DocInfo, reader: &HwpOleReader) -> Vec<model::ImageData> {
    use flate2::read::DeflateDecoder;
    use std::io::Read as _;

    let mut images = Vec::new();

    for (i, item) in doc_info.bin_data.iter().enumerate() {
        if item.bin_type != model::BinDataType::Embedding {
            images.push(model::ImageData {
                data: Vec::new(),
                mime_type: String::new(),
            });
            continue;
        }

        let stream_idx = item.storage_id.saturating_sub(1) as usize;
        let raw = if stream_idx < reader.bin_data.len() {
            &reader.bin_data[stream_idx].1
        } else {
            eprintln!("  Warning: BIN_DATA #{} references missing stream {}", i, item.storage_id);
            images.push(model::ImageData {
                data: Vec::new(),
                mime_type: String::new(),
            });
            continue;
        };

        let data = if reader.is_compressed {
            let mut decoder = DeflateDecoder::new(std::io::Cursor::new(raw));
            let mut decompressed = Vec::new();
            match decoder.read_to_end(&mut decompressed) {
                Ok(_) => decompressed,
                Err(_) => raw.clone(),
            }
        } else {
            raw.clone()
        };

        let mime_type = detect_mime(&data, &item.extension);
        eprintln!("  Image #{}: {} bytes, mime={}", i + 1, data.len(), mime_type);

        images.push(model::ImageData { data, mime_type });
    }

    images
}

fn detect_mime(data: &[u8], ext: &str) -> String {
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
