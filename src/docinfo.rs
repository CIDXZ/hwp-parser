// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Parse DocInfo records into structured data

use crate::model::*;
use crate::record::*;

pub fn parse_doc_info(records: &[Record]) -> DocInfo {
    let mut info = DocInfo {
        section_count: 1,
        face_names: Vec::new(),
        face_name_offsets: [0; 7],
        char_shapes: Vec::new(),
        para_shapes: Vec::new(),
        border_fills: Vec::new(),
        bin_data: Vec::new(),
        numberings: Vec::new(),
        bullets: Vec::new(),
        tab_defs: Vec::new(),
        styles: Vec::new(),
    };

    for rec in records {
        match rec.tag_id {
            HWPTAG_DOCUMENT_PROPERTIES => {
                if rec.data.len() >= 2 {
                    info.section_count = u16::from_le_bytes([rec.data[0], rec.data[1]]);
                }
            }
            HWPTAG_ID_MAPPINGS => {
                // Table 14: INT32 counts for [bindata, kr, en, cn, jp, other, symbol, user, ...]
                // Face names appear in file order: all KR, then EN, CN, JP, Other, Symbol, User
                // face_name_offsets[i] = cumulative start index of language group i in face_names
                if rec.data.len() >= 28 {
                    let mut offset = 0usize;
                    for lang in 0..7 {
                        info.face_name_offsets[lang] = offset;
                        let count = read_u32(&rec.data, 4 + lang * 4) as usize; // skip bindata count at offset 0
                        offset += count;
                    }
                }
            }
            HWPTAG_FACE_NAME => {
                info.face_names.push(parse_face_name(&rec.data));
            }
            HWPTAG_CHAR_SHAPE => {
                info.char_shapes.push(parse_char_shape(&rec.data));
            }
            HWPTAG_PARA_SHAPE => {
                info.para_shapes.push(parse_para_shape(&rec.data));
            }
            HWPTAG_BORDER_FILL => {
                info.border_fills.push(parse_border_fill(&rec.data));
            }
            HWPTAG_BIN_DATA => {
                info.bin_data.push(parse_bin_data(&rec.data));
            }
            HWPTAG_NUMBERING => {
                info.numberings.push(parse_numbering(&rec.data));
            }
            HWPTAG_BULLET => {
                info.bullets.push(parse_bullet(&rec.data));
            }
            HWPTAG_TAB_DEF => {
                info.tab_defs.push(parse_tab_def(&rec.data));
            }
            HWPTAG_STYLE => {
                info.styles.push(parse_style(&rec.data));
            }
            _ => {}
        }
    }

    info
}

fn read_u16(data: &[u8], offset: usize) -> u16 {
    if offset + 1 < data.len() {
        u16::from_le_bytes([data[offset], data[offset + 1]])
    } else {
        0
    }
}

fn read_i16(data: &[u8], offset: usize) -> i16 {
    if offset + 1 < data.len() {
        i16::from_le_bytes([data[offset], data[offset + 1]])
    } else {
        0
    }
}

fn read_i32(data: &[u8], offset: usize) -> i32 {
    if offset + 3 < data.len() {
        i32::from_le_bytes([data[offset], data[offset + 1], data[offset + 2], data[offset + 3]])
    } else {
        0
    }
}

fn read_u32(data: &[u8], offset: usize) -> u32 {
    if offset + 3 < data.len() {
        u32::from_le_bytes([data[offset], data[offset + 1], data[offset + 2], data[offset + 3]])
    } else {
        0
    }
}

fn parse_face_name(data: &[u8]) -> FaceName {
    if data.len() < 3 {
        return FaceName {
            name: String::new(),
        };
    }
    // Byte 0: properties
    // Byte 1-2: name length (in WCHAR count)
    let name_len = read_u16(data, 1) as usize;
    let mut name = String::new();
    let name_start = 3;
    for i in 0..name_len {
        let offset = name_start + i * 2;
        if offset + 1 < data.len() {
            let ch = u16::from_le_bytes([data[offset], data[offset + 1]]);
            if let Some(c) = char::from_u32(ch as u32) {
                name.push(c);
            }
        }
    }
    FaceName { name }
}

fn parse_char_shape(data: &[u8]) -> CharShape {
    // CharShape is a large record. Key fields:
    // Offset 0-13: face name IDs (7 x WORD) for each language
    // Offset 14-27: width ratios (7 x UINT8) - skip
    // Offset 21-27: spacing (7 x INT8) - skip
    // Offset 28-41: relative sizes (7 x UINT8) - skip
    // Offset 35-41: char positions (7 x INT8) - skip
    // Offset 42-69: font sizes (7 x INT32) -- actually the sizes are at a different offset
    // The actual layout from the spec (Table 39):
    // WORD array[7]  = 14 bytes: face name IDs (0-13)
    // UINT8 array[7] = 7 bytes: width ratios (14-20)
    // INT8 array[7]  = 7 bytes: char spacing (21-27)
    // UINT8 array[7] = 7 bytes: relative sizes (28-34)
    // INT8 array[7]  = 7 bytes: char positions (35-41)
    // INT32          = 4 bytes: base size (42-45) -- this is the font size in HWPUNIT
    // UINT32         = 4 bytes: char shape attrs (46-49)
    // INT8 array[7]  = 7 bytes: shadow spacing (50-56) -- actually these might be elsewhere
    // ... more fields
    // Let me just parse what we need

    let mut face_name_ids = [0u16; 7];
    let mut font_sizes = [0i32; 7];

    // Face name IDs: 7 x WORD at offset 0
    for i in 0..7 {
        face_name_ids[i] = read_u16(data, i * 2);
    }

    // Width ratios (장평) at offset 14-20: UINT8[7], 50-200% (default 100)
    let mut width_ratios = [100u8; 7];
    if data.len() >= 21 {
        for i in 0..7 {
            width_ratios[i] = data[14 + i];
        }
    }

    // Letter spacing at offset 21 (INT8, first language = Korean)
    let letter_spacing = if data.len() > 21 { data[21] as i8 } else { 0 };

    // Base font size at offset 42 (INT32)
    let base_size = read_i32(data, 42);
    for size in &mut font_sizes {
        *size = base_size;
    }

    // Char attributes at offset 46 (UINT32) - Table 35
    let attrs = if data.len() > 49 { read_u32(data, 46) } else { 0 };
    let italic = (attrs & (1 << 0)) != 0;  // bit 0: 기울임
    let bold = (attrs & (1 << 1)) != 0;    // bit 1: 진하게
    let underline_type = (attrs >> 2) & 0x03; // bits 2-3: underline type (0=none,1=under,3=above)
    let underline = underline_type == 1 || underline_type == 3;
    let superscript = (attrs & (1 << 15)) != 0; // bit 15
    let subscript = (attrs & (1 << 16)) != 0;   // bit 16
    let strikeout_type = (attrs >> 18) & 0x07; // bits 18-20: strikeout type
    let strikeout_shape = (attrs >> 26) & 0x0F; // bits 26-29: strikeout line shape (Table 25, 0-6 valid)
    let strikeout = strikeout_type != 0 && strikeout_shape <= 6;
    let emphasis_type = (attrs >> 21) & 0x0F; // bits 21-24: emphasis type (0=none, 1=dot, 2=circle, etc.)
    let emphasis = emphasis_type != 0;

    // Text color: COLORREF at offset 52
    let text_color = if data.len() > 55 { read_u32(data, 52) } else { 0 };
    // Underline color: COLORREF at offset 56
    let underline_color = if data.len() > 59 { read_u32(data, 56) } else { 0 };
    // Strikeout color: COLORREF at offset 70 (5.0.3.0+)
    let strikeout_color = if data.len() > 73 { read_u32(data, 70) } else { 0 };

    CharShape {
        face_name_ids,
        font_sizes,
        width_ratios,
        letter_spacing,
        bold,
        italic,
        underline,
        strikeout,
        emphasis,
        superscript,
        subscript,
        text_color,
        underline_color,
        strikeout_color,
    }
}

fn parse_para_shape(data: &[u8]) -> ParaShape {
    // ParaShape (Table 42):
    // UINT32  = 4 bytes: properties (0-3)
    //   bits 0-1: alignment
    // INT32   = 4 bytes: left margin (4-7)
    // INT32   = 4 bytes: right margin (8-11)
    // INT32   = 4 bytes: indent (12-15)
    // INT32   = 4 bytes: top paragraph spacing (16-19)
    // INT32   = 4 bytes: bottom paragraph spacing (20-23)
    // INT32   = 4 bytes: line spacing (24-27)
    // ... more fields

    let props = read_u32(data, 0);
    // Table 44: bits 0-1 = line spacing type, bits 2-4 = alignment
    let alignment = match (props >> 2) & 0x07 {
        0 => Alignment::Justify,
        1 => Alignment::Left,
        2 => Alignment::Right,
        3 => Alignment::Center,
        4 => Alignment::Distribute,
        5 => Alignment::DistributeSpace,
        _ => Alignment::Left,
    };

    let left_margin = read_i32(data, 4);
    let right_margin = read_i32(data, 8);
    let indent = read_i32(data, 12);
    let spacing_top = read_i32(data, 16);    // Table 43: paragraph spacing above
    let spacing_bottom = read_i32(data, 20); // Table 43: paragraph spacing below

    // Line spacing: old type in props1 bits 0-1, new type in props3 bits 0-4 (5.0.2.5+)
    // Props3 at offset 46: props1(4)+margins(16)+spacing(8)+line_old(4)+tabdef(2)+numid(2)+bfid(2)+borders(8)+props2(4) = 46
    let old_ls_type = (props & 0x03) as u8;
    let line_spacing_type = if data.len() > 49 {
        (read_u32(data, 46) & 0x1F) as u8
    } else {
        old_ls_type
    };
    // New line spacing at offset 50 (5.0.2.5+), fallback to old at offset 24
    let line_spacing = if data.len() > 53 {
        read_i32(data, 50)
    } else {
        read_i32(data, 24)
    };

    // Head type and level from props1
    let head_type = ((props >> 23) & 0x03) as u8;
    let head_level = ((props >> 25) & 0x07) as u8;

    // TabDef ID at offset 28-29
    let tab_def_id = read_u16(data, 28);

    // Numbering/bullet ID at offset 30-31
    let numbering_id = read_u16(data, 30);

    // BorderFill ID at offset 32-33 (1-based)
    let border_fill_id = read_u16(data, 32);

    // Border spacing at offsets 34-41 (INT16 × 4: left, right, top, bottom)
    let border_spacing = [
        read_i16(data, 34),
        read_i16(data, 36),
        read_i16(data, 38),
        read_i16(data, 40),
    ];

    ParaShape {
        alignment,
        left_margin,
        right_margin,
        indent,
        spacing_top,
        spacing_bottom,
        line_spacing_type,
        line_spacing,
        head_type,
        head_level,
        numbering_id,
        tab_def_id,
        border_fill_id,
        border_spacing,
    }
}

fn parse_border_fill(data: &[u8]) -> BorderFill {
    // BorderFill: spec Table 23 says separate arrays but empirical data proves
    // the actual binary layout is per-side structs: type(1)+width(1)+color(4) = 6 bytes each.
    // (Verified by examining BORDER_FILL records with repeating 6-byte pattern.)
    // After 4 sides (24 bytes) + props(2) = 26 bytes, then diagonal(1+1+4) + fill(n).
    let mut border_types = [0u8; 4];
    let mut border_widths = [0u8; 4];
    let mut border_colors = [0u32; 4];

    for i in 0..4 {
        let base = 2 + i * 6;
        if base + 5 < data.len() {
            border_types[i] = data[base];
            border_widths[i] = data[base + 1];
            border_colors[i] = read_u32(data, base + 2);
        }
    }

    // Diagonal at offset 26: type(1) + width(1) + color(4)
    // Fill info starts at offset 32
    let fill = parse_fill_info(data, 32);

    BorderFill {
        border_types,
        border_widths,
        border_colors,
        fill,
    }
}

fn parse_bin_data(data: &[u8]) -> BinDataItem {
    let props = read_u16(data, 0);
    let bin_type = match props & 0x0F {
        0 => BinDataType::Link,
        1 => BinDataType::Embedding,
        2 => BinDataType::Storage,
        _ => BinDataType::Embedding,
    };

    let (storage_id, extension) = if bin_type == BinDataType::Embedding {
        // For EMBEDDING: storage_id(2) + ext_len(2) + ext(2*len)
        let sid = read_u16(data, 2);
        let ext_len = read_u16(data, 4) as usize;
        let mut ext = String::new();
        for i in 0..ext_len {
            let offset = 6 + i * 2;
            if offset + 1 < data.len() {
                let ch = u16::from_le_bytes([data[offset], data[offset + 1]]);
                if let Some(c) = char::from_u32(ch as u32) {
                    ext.push(c);
                }
            }
        }
        (sid, ext)
    } else {
        (0, String::new())
    };

    BinDataItem {
        bin_type,
        storage_id,
        extension,
    }
}

fn parse_numbering(data: &[u8]) -> Numbering {
    let mut levels = Vec::new();
    let mut pos = 0;

    // 7 levels, each: header(12) + format_len(2) + format_chars(2*len)
    for _ in 0..7 {
        if pos + 14 > data.len() {
            break;
        }
        let props = read_u32(data, pos);
        let format_type = ((props >> 5) & 0x0F) as u8;
        pos += 12; // skip props(4) + width(2) + distance(2) + cs_id(4)

        let fmt_len = read_u16(data, pos) as usize;
        pos += 2;

        let mut format_string = String::new();
        for _ in 0..fmt_len {
            if pos + 2 <= data.len() {
                let ch = u16::from_le_bytes([data[pos], data[pos + 1]]);
                if let Some(c) = char::from_u32(ch as u32) {
                    format_string.push(c);
                }
                pos += 2;
            }
        }

        levels.push(NumberingLevel {
            format_type,
            format_string,
        });
    }

    // Start number
    let start_number = if pos + 2 <= data.len() {
        let v = read_u16(data, pos);
        pos += 2;
        v
    } else {
        1
    };

    // Extended start numbers per level (5.0.2.5+)
    let mut start_numbers = Vec::new();
    for _ in 0..7 {
        if pos + 4 <= data.len() {
            start_numbers.push(read_u32(data, pos));
            pos += 4;
        }
    }

    Numbering {
        levels,
        start_number,
        start_numbers,
    }
}

fn parse_bullet(data: &[u8]) -> Bullet {
    // Header(12) + bullet_char(2)
    let bullet_char = if data.len() >= 14 {
        let ch = u16::from_le_bytes([data[12], data[13]]);
        char::from_u32(ch as u32).unwrap_or('-')
    } else {
        '-'
    };
    Bullet { bullet_char }
}

fn parse_tab_def(data: &[u8]) -> TabDef {
    // Table 36: props(4) + count(4) + tabs(8*count)
    // Props (Table 37): bit 0 = auto left tab, bit 1 = auto right tab
    if data.len() < 8 {
        return TabDef { auto_left: false, auto_right: false, tabs: Vec::new() };
    }
    let props = read_u32(data, 0);
    let count = read_u32(data, 4) as usize;
    let mut tabs = Vec::with_capacity(count);
    let mut off = 8;
    for _ in 0..count {
        if off + 8 > data.len() { break; }
        let position = read_u32(data, off);
        let tab_type = data[off + 4];
        let fill_type = data[off + 5];
        tabs.push(TabItem { position, tab_type, fill_type });
        off += 8;
    }
    TabDef {
        auto_left: (props & 1) != 0,
        auto_right: (props & 2) != 0,
        tabs,
    }
}

fn parse_style(data: &[u8]) -> Style {
    // Table 11: name_len(2) + name(2*len) + en_name_len(2) + en_name(2*len)
    //   + type(1) + next_style(1) + lang_id(2) + para_shape_id(2) + char_shape_id(2)
    let mut pos = 0;
    let name = read_wstring(data, &mut pos);
    let en_name = read_wstring(data, &mut pos);
    let style_type = if pos < data.len() { data[pos] } else { 0 };
    pos += 1;
    let next_style_id = if pos < data.len() { data[pos] } else { 0 };
    pos += 1;
    let _lang_id = if pos + 2 <= data.len() { read_u16(data, pos) } else { 0 };
    pos += 2;
    let para_shape_id = if pos + 2 <= data.len() { read_u16(data, pos) } else { 0 };
    pos += 2;
    let char_shape_id = if pos + 2 <= data.len() { read_u16(data, pos) } else { 0 };
    Style { name, en_name, style_type, next_style_id, para_shape_id, char_shape_id }
}

fn read_wstring(data: &[u8], pos: &mut usize) -> String {
    if *pos + 2 > data.len() { return String::new(); }
    let len = u16::from_le_bytes([data[*pos], data[*pos + 1]]) as usize;
    *pos += 2;
    let mut s = String::new();
    for i in 0..len {
        let off = *pos + i * 2;
        if off + 1 < data.len() {
            let ch = u16::from_le_bytes([data[off], data[off + 1]]);
            if let Some(c) = char::from_u32(ch as u32) {
                s.push(c);
            }
        }
    }
    *pos += len * 2;
    s
}

fn parse_fill_info(data: &[u8], offset: usize) -> FillInfo {
    // Fill info (Table 28): UINT32 fill type, then type-specific data
    let mut fill = FillInfo::default();
    if offset + 4 > data.len() {
        return fill;
    }
    let fill_type = read_u32(data, offset);
    let mut pos = offset + 4;

    // Solid fill (type & 0x01): COLORREF bg + COLORREF fg + INT32 pattern
    if fill_type & 0x01 != 0 {
        if pos + 4 <= data.len() {
            fill.solid_color = Some(read_u32(data, pos));
        }
        pos += 12; // bg(4) + fg(4) + pattern(4)
    }

    // Gradient fill (type & 0x04): Table 28
    if fill_type & 0x04 != 0 {
        if pos + 12 <= data.len() {
            let gradient_type = i16::from_le_bytes([data[pos], data[pos + 1]]) as u8;
            let angle = i16::from_le_bytes([data[pos + 2], data[pos + 3]]);
            let center_x = i16::from_le_bytes([data[pos + 4], data[pos + 5]]);
            let center_y = i16::from_le_bytes([data[pos + 6], data[pos + 7]]);
            let blur = i16::from_le_bytes([data[pos + 8], data[pos + 9]]);
            let num_colors = i16::from_le_bytes([data[pos + 10], data[pos + 11]]) as usize;
            pos += 12;

            // Color stop positions (only if num_colors > 2)
            let mut positions = Vec::new();
            if num_colors > 2 {
                for _ in 0..num_colors {
                    if pos + 4 <= data.len() {
                        positions.push(read_i32(data, pos));
                        pos += 4;
                    }
                }
            }

            // Colors
            let mut colors = Vec::new();
            for _ in 0..num_colors {
                if pos + 4 <= data.len() {
                    colors.push(read_u32(data, pos));
                    pos += 4;
                }
            }

            fill.gradient = Some(GradientFill {
                gradient_type,
                angle,
                center_x,
                center_y,
                blur,
                colors,
                positions,
            });
        }
    }

    // Image fill (type & 0x02): Table 31-32
    if fill_type & 0x02 != 0 {
        if pos + 6 <= data.len() {
            let img_fill_type = data[pos];
            let brightness = data[pos + 1] as i8;
            let contrast = data[pos + 2] as i8;
            let effect = data[pos + 3];
            let bin_item_id = read_u16(data, pos + 4);

            fill.image_fill = Some(ImageFill {
                fill_type: img_fill_type,
                bin_item_id,
                brightness,
                contrast,
                effect,
            });
        }
    }

    fill
}
