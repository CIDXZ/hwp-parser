// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Parse section records into a structured Section with paragraphs and tables.
///
/// The record stream is a flat list but has hierarchical structure via levels.
/// Key pattern:
///   PARA_HEADER (level 0)     -> starts a paragraph
///     PARA_TEXT (level 1)     -> paragraph text
///     PARA_CHAR_SHAPE (level 1)
///     PARA_LINE_SEG (level 1)
///     CTRL_HEADER (level 1)   -> starts a control (table, section def, etc.)
///       TABLE (level 2)       -> table properties
///       LIST_HEADER (level 2) -> cell header + properties
///         PARA_HEADER (level 3) -> cell paragraph (recursive)
///           ...

use crate::caption::{place_floating, place_inline, Caption, Side};
use crate::model::*;
use crate::record::*;

pub fn parse_section(records: &[Record]) -> Section {
    let mut ctx = ParseContext {
        records,
        pos: 0,
        page_def: PageDef::default(),
        headers: Vec::new(),
        footers: Vec::new(),
        footnotes: Vec::new(),
        endnotes: Vec::new(),
        column_count: 1,
    };
    let content = parse_paragraph_list(&mut ctx, 0);
    Section {
        page_def: ctx.page_def,
        content,
        headers: ctx.headers,
        footers: ctx.footers,
        footnotes: ctx.footnotes,
        endnotes: ctx.endnotes,
        column_count: ctx.column_count,
    }
}

struct ParseContext<'a> {
    records: &'a [Record],
    pos: usize,
    page_def: PageDef,
    headers: Vec<HeaderFooter>,
    footers: Vec<HeaderFooter>,
    footnotes: Vec<Footnote>,
    endnotes: Vec<Footnote>,
    column_count: u16,
}

impl<'a> ParseContext<'a> {
    fn peek(&self) -> Option<&'a Record> {
        self.records.get(self.pos)
    }

    fn advance(&mut self) -> Option<&'a Record> {
        let rec = self.records.get(self.pos)?;
        self.pos += 1;
        Some(rec)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.records.len()
    }
}

/// Parse a list of paragraphs at the given expected level.
/// Returns ContentItems (paragraphs and tables).
fn parse_paragraph_list(ctx: &mut ParseContext, base_level: u16) -> Vec<ContentItem> {
    let mut items = Vec::new();

    while !ctx.at_end() {
        let rec = match ctx.peek() {
            Some(r) => r,
            None => break,
        };

        // If we see a record at a lower level than our base, we're done with this list
        if rec.level < base_level {
            break;
        }

        if rec.tag_id == HWPTAG_PARA_HEADER && rec.level == base_level {
            let (para, embedded_items) = parse_paragraph(ctx, base_level);
            // Always push the paragraph — it anchors any floating objects
            items.push(ContentItem::Paragraph(para));
            // Non-floating embedded items (tables, inline GSOs) follow the paragraph
            items.extend(embedded_items);
        } else if rec.level == base_level {
            // Non-paragraph record at our level — stop (e.g. LIST_HEADER for next cell)
            break;
        } else {
            // Skip records at deeper levels we don't understand
            ctx.advance();
        }
    }

    items
}

/// Parse a single paragraph starting from PARA_HEADER.
/// Returns the paragraph, and any embedded objects (tables, pictures, etc.) found in it.
fn parse_paragraph(ctx: &mut ParseContext, base_level: u16) -> (Paragraph, Vec<ContentItem>) {
    let header_rec = ctx.advance().unwrap(); // consume PARA_HEADER
    let child_level = base_level + 1;

    let mut para = Paragraph {
        text: String::new(),
        char_shape_id: 0,
        para_shape_id: 0,
        char_shapes: Vec::new(),
        hyperlinks: Vec::new(),
        notes: Vec::new(),
        auto_numbers: Vec::new(),
        rubies: Vec::new(),
        floating: Vec::new(),
    };

    // Parse PARA_HEADER data
    if header_rec.data.len() >= 10 {
        para.para_shape_id = u16::from_le_bytes([header_rec.data[8], header_rec.data[9]]);
    }
    // nchars
    let nchars = if header_rec.data.len() >= 4 {
        let raw = u32::from_le_bytes([
            header_rec.data[0], header_rec.data[1],
            header_rec.data[2], header_rec.data[3],
        ]);
        raw & 0x7FFFFFFF
    } else {
        0
    };

    let mut embedded: Vec<ContentItem> = Vec::new();
    let mut decoded: Option<DecodedText> = None;
    let mut ctrl_index: usize = 0; // tracks which ctrl we're at when processing CTRL_HEADERs

    // Consume child records
    while !ctx.at_end() {
        let rec = match ctx.peek() {
            Some(r) => r,
            None => break,
        };

        // If we hit a record at our base level or lower, this paragraph is done
        if rec.level <= base_level {
            break;
        }

        match rec.tag_id {
            HWPTAG_PARA_TEXT if rec.level == child_level => {
                let rec = ctx.advance().unwrap();
                let d = decode_hwp_text(&rec.data);
                para.text = d.text.clone();
                decoded = Some(d);
            }
            HWPTAG_PARA_CHAR_SHAPE if rec.level == child_level => {
                let rec = ctx.advance().unwrap();
                para.char_shapes = parse_char_shape_refs(&rec.data);
                if let Some(first) = para.char_shapes.first() {
                    para.char_shape_id = first.char_shape_id;
                }
            }
            HWPTAG_CTRL_HEADER if rec.level == child_level => {
                let ctrl_rec = ctx.advance().unwrap();
                let ctrl_id = if ctrl_rec.data.len() >= 4 {
                    u32::from_le_bytes([
                        ctrl_rec.data[0], ctrl_rec.data[1],
                        ctrl_rec.data[2], ctrl_rec.data[3],
                    ])
                } else {
                    0
                };

                // Track control position for text mapping
                let char_pos = decoded
                    .as_ref()
                    .and_then(|d| d.ext_ctrl_positions.get(ctrl_index).copied())
                    .unwrap_or(0);
                ctrl_index += 1;

                // Check if this is a table control: 'tbl ' = 0x7462_6C20
                let is_table = ctrl_id == make_4chid(b't', b'b', b'l', b' ');
                // Equations ('eqed') share the common object header with
                // 'gso ' and keep their script in an EQEDIT child record.
                let is_gso = ctrl_id == make_4chid(b'g', b's', b'o', b' ')
                    || ctrl_id == make_4chid(b'e', b'q', b'e', b'd');

                if is_table {
                    let (table, caption) = parse_table_control(ctx, child_level);
                    embedded.extend(place_inline(vec![ContentItem::Table(table)], caption));
                } else if is_gso {
                    // Table 69: ctrl_id(4)+props(4)+vert_off(4)+horiz_off(4)+width(4)+height(4)+z_order(4)
                    let (gso_w, gso_h, gso_pos) = if ctrl_rec.data.len() >= 28 {
                        let props = u32::from_le_bytes([ctrl_rec.data[4], ctrl_rec.data[5], ctrl_rec.data[6], ctrl_rec.data[7]]);
                        (
                            u32::from_le_bytes([ctrl_rec.data[16], ctrl_rec.data[17], ctrl_rec.data[18], ctrl_rec.data[19]]),
                            u32::from_le_bytes([ctrl_rec.data[20], ctrl_rec.data[21], ctrl_rec.data[22], ctrl_rec.data[23]]),
                            GsoPosition {
                                vert_offset: i32::from_le_bytes([ctrl_rec.data[8], ctrl_rec.data[9], ctrl_rec.data[10], ctrl_rec.data[11]]),
                                horiz_offset: i32::from_le_bytes([ctrl_rec.data[12], ctrl_rec.data[13], ctrl_rec.data[14], ctrl_rec.data[15]]),
                                vert_ref: ((props >> 3) & 0x3) as u8,
                                horiz_ref: ((props >> 8) & 0x3) as u8,
                                as_char: props & 1 != 0,
                                z_order: i32::from_le_bytes([ctrl_rec.data[24], ctrl_rec.data[25], ctrl_rec.data[26], ctrl_rec.data[27]]),
                            },
                        )
                    } else {
                        (0, 0, GsoPosition::default())
                    };
                    let (items, caption) = parse_gso_control(ctx, child_level, gso_w, gso_h, gso_pos);
                    // Per spec: as_char=true → inline in text flow
                    //           as_char=false → floating, anchored to this paragraph
                    if gso_pos.as_char {
                        embedded.extend(place_inline(items, caption));
                    } else {
                        para.floating.extend(place_floating(items, caption, gso_w, gso_h, gso_pos));
                    }
                } else if ctrl_id == make_4chid(b's', b'e', b'c', b'd') {
                    // Section definition — parse children for PAGE_DEF
                    parse_secd_children(ctx, child_level);
                } else if ctrl_id == make_4chid(b'h', b'e', b'a', b'd') {
                    // Header (Table 140): props(4) at offset 4, bits 0-1 = page kind
                    let page_kind = if ctrl_rec.data.len() >= 8 {
                        (u32::from_le_bytes([ctrl_rec.data[4], ctrl_rec.data[5], ctrl_rec.data[6], ctrl_rec.data[7]]) & 0x03) as u8
                    } else { 0 };
                    let content = parse_list_content(ctx, child_level);
                    // Deduplicate: later header with same page_kind overrides earlier one
                    if let Some(existing) = ctx.headers.iter_mut().find(|h| h.page_kind == page_kind) {
                        existing.content = content;
                    } else {
                        ctx.headers.push(HeaderFooter { page_kind, content });
                    }
                } else if ctrl_id == make_4chid(b'f', b'o', b'o', b't') {
                    // Footer (Table 140): same layout as header
                    let page_kind = if ctrl_rec.data.len() >= 8 {
                        (u32::from_le_bytes([ctrl_rec.data[4], ctrl_rec.data[5], ctrl_rec.data[6], ctrl_rec.data[7]]) & 0x03) as u8
                    } else { 0 };
                    let content = parse_list_content(ctx, child_level);
                    // Deduplicate: later footer with same page_kind overrides earlier one
                    if let Some(existing) = ctx.footers.iter_mut().find(|f| f.page_kind == page_kind) {
                        existing.content = content;
                    } else {
                        ctx.footers.push(HeaderFooter { page_kind, content });
                    }
                } else if ctrl_id == make_4chid(b'f', b'n', b' ', b' ') {
                    // Footnote (4.3.10.4): paragraph list, 8 bytes garbage in ctrl data
                    let content = parse_list_content(ctx, child_level);
                    ctx.footnotes.push(Footnote { content });
                    para.notes.push(NoteRef { char_pos, number: ctx.footnotes.len(), endnote: false });
                } else if ctrl_id == make_4chid(b'e', b'n', b' ', b' ') {
                    // Endnote (4.3.10.4): paragraph list, 8 bytes garbage in ctrl data
                    let content = parse_list_content(ctx, child_level);
                    ctx.endnotes.push(Footnote { content });
                    para.notes.push(NoteRef { char_pos, number: ctx.endnotes.len(), endnote: true });
                } else if ctrl_id == make_4chid(b'c', b'o', b'l', b'd') {
                    // Column definition (Table 138/139): props at offset 4
                    if ctrl_rec.data.len() >= 6 {
                        let props = u16::from_le_bytes([ctrl_rec.data[4], ctrl_rec.data[5]]);
                        let col_count = ((props >> 2) & 0xFF) as u16;
                        if col_count > 0 {
                            ctx.column_count = col_count;
                        }
                    }
                    skip_children(ctx, child_level);
                } else if ctrl_id == make_4chid(b'a', b't', b'n', b'o') {
                    // Auto numbering (Table 142): props(4)+number(2)+...
                    // Props bits 0-3 = number kind (0=page, 1=footnote, 2=endnote, 3=figure, 4=table, 5=equation)
                    if ctrl_rec.data.len() >= 10 {
                        let number = u16::from_le_bytes([ctrl_rec.data[8], ctrl_rec.data[9]]);
                        let text = number.to_string();
                        para.auto_numbers.push(AutoNumber { char_pos, text });
                    }
                    skip_children(ctx, child_level);
                } else if ctrl_id == make_4chid(b't', b'd', b'u', b't') {
                    // Ruby text / 덧말 (Table 151)
                    // ctrl_id(4) + main_len(2) + main_text(2*len) + sub_len(2) + sub_text(2*len)
                    //   + position(4) + fsizeratio(4) + option(4) + style(4) + alignment(4)
                    if let Some(ruby) = parse_ruby_text(&ctrl_rec.data, char_pos) {
                        para.rubies.push(ruby);
                    }
                    skip_children(ctx, child_level);
                } else if (ctrl_id >> 24) == b'%' as u32 {
                    // Field start (Table 152): ctrl_id(4)+props(4)+etc(1)+cmd_len(2)+cmd(2*len)+id(4)
                    let is_hlk = ctrl_id == make_4chid(b'%', b'h', b'l', b'k');
                    if is_hlk && ctrl_rec.data.len() >= 11 {
                        let cmd_len = u16::from_le_bytes([ctrl_rec.data[9], ctrl_rec.data[10]]) as usize;
                        let mut cmd = String::new();
                        for j in 0..cmd_len {
                            let off = 11 + j * 2;
                            if off + 1 < ctrl_rec.data.len() {
                                let ch = u16::from_le_bytes([ctrl_rec.data[off], ctrl_rec.data[off + 1]]);
                                if let Some(c) = char::from_u32(ch as u32) {
                                    cmd.push(c);
                                }
                            }
                        }
                        // Extract URL from command: "url;anchor;target;tooltip;"
                        let url = extract_hyperlink_url(&cmd);
                        if !url.is_empty() {
                            para.hyperlinks.push(Hyperlink { char_pos, end_pos: None, url });
                        }
                    }
                    skip_children(ctx, child_level);
                } else if ctrl_id == make_4chid(b'p', b'g', b'n', b'p') {
                    // Page number position (Table 149). This only says where Hancom
                    // prints page numbers in the page margin; it is not inline text,
                    // and continuous HTML has no pages, so it renders as nothing.
                    skip_children(ctx, child_level);
                } else {
                    // Skip other control types (pghd, tcps, etc.)
                    skip_children(ctx, child_level);
                }
            }
            _ => {
                // Skip other child records (PARA_LINE_SEG, PARA_RANGE_TAG, etc.)
                ctx.advance();
            }
        }
    }

    // If nchars == 0, it's an empty paragraph (just a break)
    if nchars == 0 && para.text.is_empty() {
        para.text = String::new();
    }

    if let Some(d) = &decoded {
        // Char shape run offsets are raw WCHAR offsets; convert to char indices.
        for run in &mut para.char_shapes {
            run.start_pos = d.char_index(run.start_pos as usize) as u32;
        }
        // A hyperlink ends at the first field end at or after its start.
        for link in &mut para.hyperlinks {
            link.end_pos = d.field_ends.iter().copied().find(|&e| e >= link.char_pos);
        }
    }

    (para, embedded)
}

/// Parse the caption of a table or drawing object, starting at its LIST_HEADER.
/// Table 71/72: after the 8-byte list header come props(4), width(4), gap(2)
/// and the last text width(4). Props bits 0-1 = side (0=left, 1=right, 2=top,
/// 3=bottom).
fn parse_caption(ctx: &mut ParseContext, list_level: u16) -> Caption {
    let data = ctx.advance().map(|r| r.data.clone()).unwrap_or_default();
    let byte = |i: usize| data.get(i).copied().unwrap_or(0);
    let side = match data.get(8).map(|b| b & 0x03) {
        Some(0) => Side::Left,
        Some(1) => Side::Right,
        Some(2) => Side::Top,
        _ => Side::Bottom,
    };
    Caption {
        side,
        width: u32::from_le_bytes([byte(12), byte(13), byte(14), byte(15)]),
        gap: u16::from_le_bytes([byte(16), byte(17)]) as u32,
        content: parse_paragraph_list(ctx, list_level),
    }
}

/// Parse a table control and its cells.
fn parse_table_control(ctx: &mut ParseContext, ctrl_level: u16) -> (Table, Option<Caption>) {
    let table_level = ctrl_level + 1;
    let mut table_data: Option<(u16, u16, u16, u16, [u16; 4], Vec<u16>)> = None; // rows, cols, spacing, border_fill_id, default_margins, row_heights
    let mut cells: Vec<Cell> = Vec::new();
    let mut caption = None;

    while !ctx.at_end() {
        let rec = match ctx.peek() {
            Some(r) => r,
            None => break,
        };

        if rec.level <= ctrl_level {
            break;
        }

        match rec.tag_id {
            HWPTAG_TABLE if rec.level == table_level => {
                let rec = ctx.advance().unwrap();
                if rec.data.len() >= 18 {
                    let rows = u16::from_le_bytes([rec.data[4], rec.data[5]]);
                    let cols = u16::from_le_bytes([rec.data[6], rec.data[7]]);
                    let spacing = u16::from_le_bytes([rec.data[8], rec.data[9]]);
                    // Table 77: inner margins (left, right, top, bottom) at offset 10
                    let default_margins = [
                        u16::from_le_bytes([rec.data[10], rec.data[11]]),
                        u16::from_le_bytes([rec.data[12], rec.data[13]]),
                        u16::from_le_bytes([rec.data[14], rec.data[15]]),
                        u16::from_le_bytes([rec.data[16], rec.data[17]]),
                    ];
                    // Row Size: UINT16[rows] at offset 18. Despite the name this
                    // is the number of cells in each row, not a height.
                    let mut row_heights = Vec::with_capacity(rows as usize);
                    for r in 0..rows as usize {
                        let off = 18 + r * 2;
                        if off + 1 < rec.data.len() {
                            row_heights.push(u16::from_le_bytes([rec.data[off], rec.data[off + 1]]));
                        }
                    }
                    // Border fill ID is after row sizes
                    let bf_offset = 18 + (rows as usize * 2);
                    let bf_id = if bf_offset + 1 < rec.data.len() {
                        u16::from_le_bytes([rec.data[bf_offset], rec.data[bf_offset + 1]])
                    } else {
                        0
                    };
                    table_data = Some((rows, cols, spacing, bf_id, default_margins, row_heights));
                }
            }
            // Cells come after the TABLE record; a list before it is the caption.
            HWPTAG_LIST_HEADER if rec.level == table_level && table_data.is_none() => {
                caption = Some(parse_caption(ctx, table_level));
            }
            HWPTAG_LIST_HEADER if rec.level == table_level => {
                let rec = ctx.advance().unwrap();
                // LIST_HEADER: the spec (Table 65) gives a 2-byte paragraph count
                // followed by UINT32 properties, but real files store the count in
                // 4 bytes, so the properties sit at offset 4 (checked against the
                // same documents saved as HWPX). Bits 5-6 = vertical alignment
                // (0=top, 1=center, 2=bottom). Cell properties (Table 80) start at 8.
                let vert_align = if rec.data.len() >= 8 {
                    let props = u32::from_le_bytes([rec.data[4], rec.data[5], rec.data[6], rec.data[7]]);
                    ((props >> 5) & 0x03) as u8
                } else { 0 };
                if rec.data.len() >= 34 {
                    let col = u16::from_le_bytes([rec.data[8], rec.data[9]]);
                    let row = u16::from_le_bytes([rec.data[10], rec.data[11]]);
                    let col_span = u16::from_le_bytes([rec.data[12], rec.data[13]]);
                    let row_span = u16::from_le_bytes([rec.data[14], rec.data[15]]);
                    let width = u32::from_le_bytes([
                        rec.data[16], rec.data[17], rec.data[18], rec.data[19],
                    ]);
                    let height = u32::from_le_bytes([
                        rec.data[20], rec.data[21], rec.data[22], rec.data[23],
                    ]);
                    // Cell margins: left, right, top, bottom (HWPUNIT16) at offsets 24-31
                    let margins = [
                        u16::from_le_bytes([rec.data[24], rec.data[25]]),
                        u16::from_le_bytes([rec.data[26], rec.data[27]]),
                        u16::from_le_bytes([rec.data[28], rec.data[29]]),
                        u16::from_le_bytes([rec.data[30], rec.data[31]]),
                    ];
                    let border_fill_id = u16::from_le_bytes([rec.data[32], rec.data[33]]);

                    // Cell content follows at the SAME level as LIST_HEADER
                    // (PARA_HEADER at table_level, with children at table_level+1)
                    let content = parse_paragraph_list(ctx, table_level);

                    cells.push(Cell {
                        col,
                        row,
                        col_span,
                        row_span,
                        width,
                        height,
                        margins,
                        border_fill_id,
                        vert_align,
                        content,
                    });
                } else {
                    // Non-cell LIST_HEADER, skip children
                    skip_children(ctx, table_level);
                }
            }
            _ => {
                ctx.advance();
            }
        }
    }

    let (rows, cols, spacing, border_fill_id, default_margins, row_heights) =
        table_data.unwrap_or((0, 0, 0, 0, [141, 141, 141, 141], Vec::new()));

    // Replace sentinel margin values (0xFFFF) with table defaults
    for cell in &mut cells {
        for i in 0..4 {
            if cell.margins[i] == 0xFFFF {
                cell.margins[i] = default_margins[i];
            }
        }
    }

    let table = Table {
        row_count: rows,
        col_count: cols,
        cell_spacing: spacing,
        cells,
        border_fill_id,
        default_margins,
        row_heights,
    };
    (table, caption)
}

/// Parse a 'gso ' (generic shape object) control: pictures, text boxes,
/// equations or a drawing placeholder, plus the object's caption.
/// Structure: SHAPE_COMPONENT (level+1) → SHAPE_COMPONENT_PICTURE (level+2)
fn parse_gso_control(
    ctx: &mut ParseContext,
    ctrl_level: u16,
    width: u32,
    height: u32,
    position: GsoPosition,
) -> (Vec<ContentItem>, Option<Caption>) {
    let mut results: Vec<ContentItem> = Vec::new();
    let mut caption = None;
    let mut bin_data_id = 0u16;
    let mut equation_script = String::new();
    let mut drawing_type: Option<DrawingType> = None;

    while !ctx.at_end() {
        let rec = match ctx.peek() {
            Some(r) => r,
            None => break,
        };

        if rec.level <= ctrl_level {
            break;
        }

        match rec.tag_id {
            HWPTAG_SHAPE_COMPONENT => {
                // Before consuming a new SHAPE_COMPONENT, flush any pending picture
                // from the previous child (containers have multiple SHAPE_COMPONENTs)
                if bin_data_id > 0 {
                    results.push(ContentItem::Picture(Picture {
                        bin_data_id, width, height, position,
                    }));
                    bin_data_id = 0;
                }
                ctx.advance(); // consume
            }
            // Right below the control: the caption. Text boxes sit deeper, under
            // their SHAPE_COMPONENT.
            HWPTAG_LIST_HEADER if rec.level == ctrl_level + 1 => {
                caption = Some(parse_caption(ctx, ctrl_level + 1));
            }
            HWPTAG_LIST_HEADER => {
                // Text box LIST_HEADER inside a drawing object or container child.
                // Flush any pending picture first.
                if bin_data_id > 0 {
                    results.push(ContentItem::Picture(Picture {
                        bin_data_id, width, height, position,
                    }));
                    bin_data_id = 0;
                }
                let list_level = rec.level;
                ctx.advance(); // consume LIST_HEADER
                let content = parse_paragraph_list(ctx, list_level);
                results.push(ContentItem::TextBox(TextBox { width, height, content, position }));
            }
            HWPTAG_SHAPE_COMPONENT_PICTURE => {
                let rec = ctx.advance().unwrap();
                // BinItem ID at offset 71 (inside 그림 정보 Table 32)
                if rec.data.len() >= 73 {
                    bin_data_id = u16::from_le_bytes([rec.data[71], rec.data[72]]);
                }
            }
            HWPTAG_EQEDIT => {
                let rec = ctx.advance().unwrap();
                // Table 105: props(4)+script_len(2)+script(2*len)+font_size(4)+color(4)+baseline(2)
                if rec.data.len() >= 6 {
                    let script_len = u16::from_le_bytes([rec.data[4], rec.data[5]]) as usize;
                    let mut script = String::new();
                    for j in 0..script_len {
                        let off = 6 + j * 2;
                        if off + 1 < rec.data.len() {
                            let ch = u16::from_le_bytes([rec.data[off], rec.data[off + 1]]);
                            if let Some(c) = char::from_u32(ch as u32) {
                                script.push(c);
                            }
                        }
                    }
                    equation_script = script.trim_end().to_string();
                }
            }
            HWPTAG_SHAPE_COMPONENT_OLE
            | HWPTAG_SHAPE_COMPONENT_CONTAINER
            | HWPTAG_SHAPE_COMPONENT_TEXTART => {
                // OLE, container, textart — skip
                ctx.advance();
            }
            HWPTAG_SHAPE_COMPONENT_LINE => {
                ctx.advance();
                if drawing_type.is_none() { drawing_type = Some(DrawingType::Line); }
            }
            HWPTAG_SHAPE_COMPONENT_RECTANGLE => {
                ctx.advance();
                if drawing_type.is_none() { drawing_type = Some(DrawingType::Rectangle); }
            }
            HWPTAG_SHAPE_COMPONENT_ELLIPSE => {
                ctx.advance();
                if drawing_type.is_none() { drawing_type = Some(DrawingType::Ellipse); }
            }
            HWPTAG_SHAPE_COMPONENT_ARC => {
                ctx.advance();
                if drawing_type.is_none() { drawing_type = Some(DrawingType::Arc); }
            }
            HWPTAG_SHAPE_COMPONENT_POLYGON => {
                ctx.advance();
                if drawing_type.is_none() { drawing_type = Some(DrawingType::Polygon); }
            }
            HWPTAG_SHAPE_COMPONENT_CURVE => {
                ctx.advance();
                if drawing_type.is_none() { drawing_type = Some(DrawingType::Curve); }
            }
            _ => {
                ctx.advance();
            }
        }
    }

    // Flush remaining pending items
    if bin_data_id > 0 {
        results.push(ContentItem::Picture(Picture {
            bin_data_id, width, height, position,
        }));
    }
    if !equation_script.is_empty() {
        results.push(ContentItem::Equation(Equation {
            script: equation_script,
            width, height, font_size: 0, color: 0, position,
        }));
    }
    if let Some(shape_type) = drawing_type {
        if results.is_empty() {
            // Only emit a drawing placeholder if no concrete content was found
            results.push(ContentItem::Drawing(Drawing { shape_type, width, height, position }));
        }
    }

    (results, caption)
}

/// Parse a control that contains a LIST_HEADER followed by a paragraph list.
/// Used for headers, footers, footnotes, and endnotes.
fn parse_list_content(ctx: &mut ParseContext, ctrl_level: u16) -> Vec<ContentItem> {
    let list_level = ctrl_level + 1;

    while !ctx.at_end() {
        let rec = match ctx.peek() {
            Some(r) => r,
            None => break,
        };
        if rec.level <= ctrl_level {
            break;
        }
        if rec.tag_id == HWPTAG_LIST_HEADER && rec.level == list_level {
            ctx.advance(); // consume LIST_HEADER (8 bytes, Table 65)
            return parse_paragraph_list(ctx, list_level);
        } else {
            ctx.advance();
        }
    }
    Vec::new()
}

/// Parse children of a 'secd' control, extracting PAGE_DEF.
fn parse_secd_children(ctx: &mut ParseContext, ctrl_level: u16) {
    while !ctx.at_end() {
        let rec = match ctx.peek() {
            Some(r) => r,
            None => break,
        };
        if rec.level <= ctrl_level {
            break;
        }
        if rec.tag_id == HWPTAG_PAGE_DEF {
            let rec = ctx.advance().unwrap();
            ctx.page_def = parse_page_def(&rec.data);
        } else if rec.tag_id == HWPTAG_PAGE_BORDER_FILL {
            let rec = ctx.advance().unwrap();
            // Table 134: props(4) + offsets(4×2=8) + border_fill_id(2) = 14 bytes
            if rec.data.len() >= 14 {
                let bf_id = u16::from_le_bytes([rec.data[12], rec.data[13]]);
                ctx.page_def.page_border_fill_id = bf_id;
            }
        } else {
            ctx.advance();
        }
    }
}

/// Parse HWPTAG_PAGE_DEF (Table 131): 40 bytes
fn parse_page_def(data: &[u8]) -> PageDef {
    if data.len() < 40 {
        return PageDef::default();
    }
    let read_u32 = |off: usize| -> u32 {
        u32::from_le_bytes([data[off], data[off+1], data[off+2], data[off+3]])
    };
    let props = read_u32(36);
    PageDef {
        width: read_u32(0),
        height: read_u32(4),
        left_margin: read_u32(8),
        right_margin: read_u32(12),
        top_margin: read_u32(16),
        bottom_margin: read_u32(20),
        header_margin: read_u32(24),
        footer_margin: read_u32(28),
        gutter: read_u32(32),
        landscape: (props & 1) != 0,
        page_border_fill_id: 0, // set later from PAGE_BORDER_FILL record
    }
}

fn skip_children(ctx: &mut ParseContext, parent_level: u16) {
    while !ctx.at_end() {
        if let Some(rec) = ctx.peek() {
            if rec.level <= parent_level {
                break;
            }
            ctx.advance();
        } else {
            break;
        }
    }
}

/// Extract URL from HWP hyperlink command string.
/// Format: "url;anchor;target;tooltip;" with HWP escaping (\\: for :)
pub(crate) fn extract_hyperlink_url(cmd: &str) -> String {
    let url = cmd.split(';').next().unwrap_or("");
    // Unescape HWP URL encoding: \\: → :
    url.replace("\\\\:", ":").replace("\\:", ":")
}

fn make_4chid(a: u8, b: u8, c: u8, d: u8) -> u32 {
    ((a as u32) << 24) | ((b as u32) << 16) | ((c as u32) << 8) | (d as u32)
}

/// Decode HWP UTF-16LE text, returning the decoded string and
/// positions of extended inline controls (for mapping to CTRL_HEADER records).
/// Result of decoding a PARA_TEXT record.
struct DecodedText {
    text: String,
    /// Decoded char index of each *extended* control, in order. Extended
    /// controls are the ones followed by a CTRL_HEADER record, so the n-th
    /// entry here belongs to the n-th CTRL_HEADER of the paragraph.
    ext_ctrl_positions: Vec<usize>,
    /// Decoded char index of each field end (inline control 4), in order.
    field_ends: Vec<usize>,
    /// raw_to_char[r] = decoded char index at raw WCHAR offset r. Char shape
    /// runs and other paragraph offsets are stored in raw WCHAR units, where
    /// every control occupies 8 WCHARs.
    raw_to_char: Vec<usize>,
}

impl DecodedText {
    fn char_index(&self, raw: usize) -> usize {
        match self.raw_to_char.get(raw) {
            Some(&c) => c,
            None => self.raw_to_char.last().copied().unwrap_or(0),
        }
    }
}

/// Decode PARA_TEXT (spec 4.3.2 / Table 6).
///
/// Character kinds:
/// - char controls, 1 WCHAR: 0, 10 (line break), 13 (para end), 24 (hyphen),
///   25-29 (reserved), 30/31 (non-breaking / fixed-width space)
/// - inline controls, 8 WCHARs, no CTRL_HEADER: 4 (field end), 5-8, 9 (tab), 19, 20
/// - extended controls, 8 WCHARs, with a CTRL_HEADER: 1-3, 11, 12, 14-18, 21-23
fn decode_hwp_text(data: &[u8]) -> DecodedText {
    let words: Vec<u16> = data
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let mut out = DecodedText {
        text: String::new(),
        ext_ctrl_positions: Vec::new(),
        field_ends: Vec::new(),
        raw_to_char: Vec::with_capacity(words.len() + 1),
    };
    let mut nchars = 0usize;
    let mut i = 0usize;

    while i < words.len() {
        let ch = words[i];
        let width = match ch {
            1..=9 | 11 | 12 | 14..=23 => 8,
            _ => 1,
        };
        for _ in 0..width.min(words.len() - i) {
            out.raw_to_char.push(nchars);
        }
        match ch {
            1..=3 | 11 | 12 | 14..=18 | 21..=23 => out.ext_ctrl_positions.push(nchars),
            4 => out.field_ends.push(nchars),
            9 => {
                out.text.push('\t');
                nchars += 1;
            }
            5..=8 | 19 | 20 => {}
            10 => {
                out.text.push('\n');
                nchars += 1;
            }
            0 | 13 | 25..=29 => {}
            24 => {
                out.text.push('-');
                nchars += 1;
            }
            30 | 31 => {
                out.text.push(' ');
                nchars += 1;
            }
            _ => {
                // UTF-16 surrogate pairs are combined; lone surrogates dropped.
                if (0xD800..0xDC00).contains(&ch) && i + 1 < words.len() && (0xDC00..0xE000).contains(&words[i + 1]) {
                    let hi = (ch as u32 - 0xD800) << 10;
                    let lo = words[i + 1] as u32 - 0xDC00;
                    if let Some(c) = char::from_u32(0x10000 + hi + lo) {
                        out.text.push(map_hancom_pua(c));
                        out.raw_to_char.push(nchars);
                        nchars += 1;
                    }
                    i += 2;
                    continue;
                }
                if let Some(c) = char::from_u32(ch as u32) {
                    out.text.push(c);
                    nchars += 1;
                }
            }
        }
        i += width;
    }
    out.raw_to_char.push(nchars);
    out
}

/// Hancom fonts put a few common symbols in the supplementary private use
/// area. Map the ones we know to their standard Unicode equivalents so they
/// don't render as missing-glyph boxes.
fn map_hancom_pua(c: char) -> char {
    match c as u32 {
        0xF0854 => '「',
        0xF0855 => '」',
        _ => c,
    }
}

/// Parse ruby text (덧말) from CTRL_HEADER data (Table 151).
fn parse_ruby_text(data: &[u8], char_pos: usize) -> Option<RubyText> {
    if data.len() < 8 {
        return None;
    }
    let mut pos = 4; // skip ctrl_id

    // Main text: WORD(len) + WCHAR array
    if pos + 2 > data.len() { return None; }
    let main_len = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
    pos += 2;
    let mut main_text = String::new();
    for _ in 0..main_len {
        if pos + 1 < data.len() {
            let ch = u16::from_le_bytes([data[pos], data[pos + 1]]);
            if let Some(c) = char::from_u32(ch as u32) {
                main_text.push(c);
            }
            pos += 2;
        }
    }

    // Sub text: WORD(len) + WCHAR array
    if pos + 2 > data.len() { return None; }
    let sub_len = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
    pos += 2;
    let mut sub_text = String::new();
    for _ in 0..sub_len {
        if pos + 1 < data.len() {
            let ch = u16::from_le_bytes([data[pos], data[pos + 1]]);
            if let Some(c) = char::from_u32(ch as u32) {
                sub_text.push(c);
            }
            pos += 2;
        }
    }

    // Position: UINT32 (0=above, 1=below, 2=center)
    let position = if pos + 4 <= data.len() {
        let v = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        pos += 4;
        v as u8
    } else { 0 };

    // Skip fsizeratio(4) + option(4) + style(4)
    pos += 12;

    // Alignment: UINT32
    let alignment = if pos + 4 <= data.len() {
        u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as u8
    } else { 0 };

    if sub_text.is_empty() {
        return None;
    }

    Some(RubyText {
        char_pos,
        main_text,
        sub_text,
        position,
        alignment,
    })
}

fn parse_char_shape_refs(data: &[u8]) -> Vec<TextRun> {
    let mut runs = Vec::new();
    let mut i = 0;
    while i + 7 < data.len() {
        let start_pos = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        let char_shape_id = u32::from_le_bytes([data[i + 4], data[i + 5], data[i + 6], data[i + 7]]);
        runs.push(TextRun {
            start_pos,
            char_shape_id,
        });
        i += 8;
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(ws: &[u16]) -> Vec<u8> {
        ws.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn tab_is_an_eight_wchar_inline_control() {
        // "A" TAB(+6 data WCHARs + closing 9) "B" paragraph-end
        let d = decode_hwp_text(&words(&[65, 9, 1056, 0, 256, 0, 0, 0, 9, 66, 13]));
        assert_eq!(d.text, "A\tB");
        assert!(d.ext_ctrl_positions.is_empty());
    }

    #[test]
    fn extended_controls_record_positions_and_raw_offsets_map_to_chars() {
        // secd (2) + cold (2) controls, then "가나", a field end, then "다"
        let mut w = vec![2, 0, 0, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 0, 0, 2];
        w.extend([0xAC00, 0xB098]);
        w.extend([4, 0, 0, 0, 0, 0, 0, 4]);
        w.extend([0xB2E4, 13]);
        let d = decode_hwp_text(&words(&w));
        assert_eq!(d.text, "가나다");
        assert_eq!(d.ext_ctrl_positions, vec![0, 0]);
        assert_eq!(d.field_ends, vec![2]);
        // A char shape run starting at raw offset 16 starts at char 0;
        // raw offset 26 (after the field end) is char 2.
        assert_eq!(d.char_index(16), 0);
        assert_eq!(d.char_index(26), 2);
    }

    #[test]
    fn surrogate_pairs_and_hancom_brackets() {
        // U+F0854 / U+F0855 are Hancom's private-use corner brackets.
        let d = decode_hwp_text(&words(&[0xDB82, 0xDC54, 0xAC00, 0xDB82, 0xDC55]));
        assert_eq!(d.text, "「가」");
    }

    fn rec(tag_id: u16, level: u16, data: Vec<u8>) -> Record {
        Record { tag_id, level, data }
    }

    /// PARA_HEADER plus PARA_TEXT at `level`.
    fn para(level: u16, text: &str) -> Vec<Record> {
        let mut w: Vec<u16> = text.encode_utf16().collect();
        w.push(13);
        let mut head = (w.len() as u32).to_le_bytes().to_vec();
        head.resize(22, 0);
        vec![rec(HWPTAG_PARA_HEADER, level, head), rec(HWPTAG_PARA_TEXT, level + 1, words(&w))]
    }

    fn ctrl(id: &[u8; 4], props: u32) -> Record {
        let mut d: Vec<u8> = id.iter().rev().copied().collect();
        d.extend(props.to_le_bytes());
        d.resize(46, 0);
        rec(HWPTAG_CTRL_HEADER, 1, d)
    }

    fn caption_list(level: u16, side: u8) -> Record {
        let mut d = vec![1, 0, 0, 0, 0, 0, 0, 0, side];
        d.resize(22, 0);
        rec(HWPTAG_LIST_HEADER, level, d)
    }

    fn text_of(items: &[ContentItem]) -> Vec<String> {
        items
            .iter()
            .flat_map(|i| match i {
                ContentItem::Paragraph(p) => {
                    let mut v = vec![p.text.trim().to_string()];
                    v.extend(text_of(&p.floating));
                    v
                }
                ContentItem::TextBox(t) => text_of(&t.content),
                ContentItem::Table(t) => vec![format!("table of {}", t.cells.len())],
                _ => vec!["object".to_string()],
            })
            .filter(|s| !s.is_empty())
            .collect()
    }

    #[test]
    fn table_captions_keep_their_side() {
        for (side, expected) in [(2, ["단위: 명", "table of 1"]), (3, ["table of 1", "단위: 명"])] {
            let mut r = para(0, "");
            r.push(ctrl(b"tbl ", 1));
            r.push(caption_list(2, side));
            r.extend(para(2, "단위: 명"));
            let mut table = vec![0u8; 22];
            (table[4], table[6], table[18]) = (1, 1, 1);
            r.push(rec(HWPTAG_TABLE, 2, table));
            let mut cell = vec![0u8; 34];
            (cell[12], cell[14]) = (1, 1);
            r.push(rec(HWPTAG_LIST_HEADER, 2, cell));
            r.extend(para(2, "값"));
            assert_eq!(text_of(&parse_section(&r).content), expected);
        }
    }

    #[test]
    fn captions_and_grouped_text_boxes_are_all_kept() {
        for as_char in [0, 1] {
            let mut r = para(0, "");
            r.push(ctrl(b"gso ", as_char));
            r.push(caption_list(2, 3));
            r.extend(para(2, "그림 1"));
            r.push(rec(HWPTAG_SHAPE_COMPONENT, 2, vec![])); // the group
            for t in ["하나", "둘"] {
                r.push(rec(HWPTAG_SHAPE_COMPONENT, 3, vec![]));
                r.push(rec(HWPTAG_LIST_HEADER, 4, vec![0; 8]));
                r.extend(para(4, t));
            }
            assert_eq!(text_of(&parse_section(&r).content), ["하나", "둘", "그림 1"]);
        }
    }
}
