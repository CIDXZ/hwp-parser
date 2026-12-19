// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Render HwpDocument to HTML

use crate::model::*;
use crate::sanitize::{escape_css, safe_url};
use crate::text::map_symbol_pua;
use base64::Engine as _;
use std::fmt::Write;

pub fn render_html(doc: &HwpDocument) -> String {
    let mut html = String::with_capacity(64 * 1024);

    write_header(&mut html, doc);

    html.push_str("<body>\n");

    let mut num_state = NumberingState::new();

    for (si, section) in doc.sections.iter().enumerate() {
        if si > 0 {
            html.push_str("<div class=\"hwp-page-break\"></div>\n");
        }
        let pd = &section.page_def;
        let w_mm = pd.width as f64 / 7200.0 * 25.4;
        let pad_top = pd.top_margin as f64 / 100.0;
        let pad_bottom = pd.bottom_margin as f64 / 100.0;
        let pad_left = pd.left_margin as f64 / 100.0;
        let pad_right = pd.right_margin as f64 / 100.0;
        let mut page_style = format!(
            "max-width:{:.1}mm;padding:{:.1}pt {:.1}pt {:.1}pt {:.1}pt;",
            w_mm, pad_top, pad_right, pad_bottom, pad_left
        );
        // Page background from PAGE_BORDER_FILL
        if pd.page_border_fill_id > 0 {
            let bf_idx = (pd.page_border_fill_id - 1) as usize;
            if let Some(bf) = doc.doc_info.border_fills.get(bf_idx) {
                render_fill_background(&mut page_style, &bf.fill, doc);
            }
        }
        let _ = write!(html, "<div class=\"hwp-page\" style=\"{}\">\n", page_style);

        // Render headers
        for hf in &section.headers {
            if !hf.content.is_empty() {
                html.push_str("<div class=\"hwp-header\">\n");
                render_content_list(&mut html, &hf.content, doc, &mut num_state);
                html.push_str("</div>\n");
            }
        }

        // Main content (with column layout if applicable)
        if section.column_count > 1 {
            let _ = write!(html, "<div style=\"column-count:{};\">\n", section.column_count);
        }
        render_content_list(&mut html, &section.content, doc, &mut num_state);
        if section.column_count > 1 {
            html.push_str("</div>\n");
        }

        // Render footnotes
        if !section.footnotes.is_empty() {
            html.push_str("<div class=\"hwp-footnotes\">\n");
            for (i, fn_item) in section.footnotes.iter().enumerate() {
                let _ = write!(html, "<div class=\"hwp-footnote\"><sup>{}</sup> ", i + 1);
                render_content_list(&mut html, &fn_item.content, doc, &mut num_state);
                html.push_str("</div>\n");
            }
            html.push_str("</div>\n");
        }

        // Render endnotes
        if !section.endnotes.is_empty() {
            html.push_str("<div class=\"hwp-endnotes\">\n");
            for (i, en_item) in section.endnotes.iter().enumerate() {
                let _ = write!(html, "<div class=\"hwp-footnote\"><sup>{}</sup> ", i + 1);
                render_content_list(&mut html, &en_item.content, doc, &mut num_state);
                html.push_str("</div>\n");
            }
            html.push_str("</div>\n");
        }

        // Render footers
        for hf in &section.footers {
            if !hf.content.is_empty() {
                html.push_str("<div class=\"hwp-footer\">\n");
                render_content_list(&mut html, &hf.content, doc, &mut num_state);
                html.push_str("</div>\n");
            }
        }

        html.push_str("</div>\n");
    }

    html.push_str("</body>\n</html>\n");
    html
}

fn render_content_list(
    html: &mut String,
    items: &[ContentItem],
    doc: &HwpDocument,
    num_state: &mut NumberingState,
) {
    render_content_list_ctx(html, items, doc, num_state, 0);
}

fn render_content_list_ctx(
    html: &mut String,
    items: &[ContentItem],
    doc: &HwpDocument,
    num_state: &mut NumberingState,
    cell_width: u32, // 0 = not in cell, >0 = cell width in HWPUNIT
) {
    for item in items {
        match item {
            ContentItem::Paragraph(p) => render_paragraph(html, p, doc, num_state, cell_width),
            ContentItem::Table(t) => render_table(html, t, doc, num_state),
            ContentItem::Picture(pic) => render_picture(html, pic, doc),
            ContentItem::TextBox(tb) => render_textbox(html, tb, doc, num_state),
            ContentItem::Equation(eq) => render_equation(html, eq),
            ContentItem::Drawing(d) => render_drawing(html, d),
        }
    }
}

/// Tracks numbering counters for outline/numbered paragraphs.
pub(crate) struct NumberingState {
    /// counters[numbering_id][level] = current count
    counters: std::collections::HashMap<u16, [u32; 10]>,
}

impl NumberingState {
    pub(crate) fn new() -> Self {
        Self {
            counters: std::collections::HashMap::new(),
        }
    }

    /// Advance the counter for the given numbering_id and level.
    /// Returns the new counter value. Resets all deeper levels.
    fn advance(&mut self, numbering_id: u16, level: usize) -> u32 {
        let entry = self.counters.entry(numbering_id).or_insert([0; 10]);
        entry[level] += 1;
        // Reset deeper levels
        for l in (level + 1)..10 {
            entry[l] = 0;
        }
        entry[level]
    }

    fn get(&self, numbering_id: u16, level: usize) -> u32 {
        self.counters
            .get(&numbering_id)
            .map(|c| c[level])
            .unwrap_or(0)
    }
}

/// Format a number according to HWP numbering format type (Table 41).
fn format_number(n: u32, format_type: u8) -> String {
    match format_type {
        0 => n.to_string(),                   // 1, 2, 3
        1 => format!("{}",  circled_num(n)),   // circled 1, 2, 3
        2 => to_roman_upper(n),                // I, II, III
        3 => to_roman_lower(n),                // i, ii, iii
        4 => to_alpha_upper(n),                // A, B, C
        5 => to_alpha_lower(n),                // a, b, c
        6 => format!("{}", circled_alpha_upper(n)),
        7 => format!("{}", circled_alpha_lower(n)),
        8 => to_korean_syllable(n),            // 가, 나, 다
        9 => format!("{}", circled_korean(n)),
        10 => to_korean_consonant(n),          // ㄱ, ㄴ, ㄷ
        11 => format!("{}", circled_korean_consonant(n)),
        12 => to_korean_number(n),             // 일, 이, 삼
        13 => to_chinese_number(n),            // 一, 二, 三
        _ => n.to_string(),
    }
}

fn to_roman_upper(n: u32) -> String {
    to_roman_lower(n).to_uppercase()
}

fn to_roman_lower(mut n: u32) -> String {
    let vals = [(1000,"m"),(900,"cm"),(500,"d"),(400,"cd"),(100,"c"),(90,"xc"),(50,"l"),(40,"xl"),(10,"x"),(9,"ix"),(5,"v"),(4,"iv"),(1,"i")];
    let mut s = String::new();
    for (v, r) in &vals {
        while n >= *v { s.push_str(r); n -= v; }
    }
    s
}

fn to_alpha_upper(n: u32) -> String {
    if n == 0 { return String::new(); }
    let c = (b'A' + ((n - 1) % 26) as u8) as char;
    c.to_string()
}

fn to_alpha_lower(n: u32) -> String {
    if n == 0 { return String::new(); }
    let c = (b'a' + ((n - 1) % 26) as u8) as char;
    c.to_string()
}

fn to_korean_syllable(n: u32) -> String {
    const SYLLABLES: &[char] = &['가','나','다','라','마','바','사','아','자','차','카','타','파','하'];
    if n == 0 { return String::new(); }
    let idx = ((n - 1) % SYLLABLES.len() as u32) as usize;
    SYLLABLES[idx].to_string()
}

fn to_korean_consonant(n: u32) -> String {
    const CONSONANTS: &[char] = &['ㄱ','ㄴ','ㄷ','ㄹ','ㅁ','ㅂ','ㅅ','ㅇ','ㅈ','ㅊ','ㅋ','ㅌ','ㅍ','ㅎ'];
    if n == 0 { return String::new(); }
    let idx = ((n - 1) % CONSONANTS.len() as u32) as usize;
    CONSONANTS[idx].to_string()
}

fn to_korean_number(n: u32) -> String {
    const NUMS: &[&str] = &["일","이","삼","사","오","육","칠","팔","구","십"];
    if n == 0 { return String::new(); }
    if n <= 10 { return NUMS[(n - 1) as usize].to_string(); }
    n.to_string()
}

fn to_chinese_number(n: u32) -> String {
    const NUMS: &[char] = &['一','二','三','四','五','六','七','八','九','十'];
    if n == 0 { return String::new(); }
    if n <= 10 { return NUMS[(n - 1) as usize].to_string(); }
    n.to_string()
}

fn circled_num(n: u32) -> char {
    if n >= 1 && n <= 20 {
        char::from_u32(0x2460 + n - 1).unwrap_or_else(|| char::from_u32(0x2460).unwrap())
    } else {
        char::from_u32(0x2460).unwrap()
    }
}

fn circled_alpha_upper(n: u32) -> char {
    if n >= 1 && n <= 26 { char::from_u32(0x24B6 + n - 1).unwrap_or('A') } else { 'A' }
}

fn circled_alpha_lower(n: u32) -> char {
    if n >= 1 && n <= 26 { char::from_u32(0x24D0 + n - 1).unwrap_or('a') } else { 'a' }
}

fn circled_korean(n: u32) -> char {
    // Unicode doesn't have standard circled Korean syllables; use parenthesized
    if n >= 1 && n <= 14 { char::from_u32(0x3200 + n - 1).unwrap_or('가') } else { '가' }
}

fn circled_korean_consonant(n: u32) -> char {
    if n >= 1 && n <= 14 { char::from_u32(0x3260 + n - 1).unwrap_or('ㄱ') } else { 'ㄱ' }
}

fn write_header(html: &mut String, doc: &HwpDocument) {
    let doc_info = &doc.doc_info;
    html.push_str("<!DOCTYPE html>\n<html>\n<head>\n");
    html.push_str("<meta charset=\"utf-8\">\n");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    html.push_str("<title>HWP Document</title>\n");
    html.push_str("<style>\n");

    // Base styles
    html.push_str(
        "* { margin: 0; padding: 0; box-sizing: border-box; }
body { background: #e0e0e0; font-family: 'Malgun Gothic', '맑은 고딕', sans-serif; }
.hwp-page {
  margin: 20px auto; background: white; box-shadow: 0 2px 8px rgba(0,0,0,0.2);
  min-height: 297mm; overflow: hidden;
}
p { margin: 2px 0; line-height: 1.6; min-height: 1em; }
p.empty { min-height: 1.6em; }
table {
  border-collapse: collapse; width: 100%;
  margin: 4px 0; table-layout: fixed;
}
td {
  word-break: break-word;
  font-size: 10pt;
  overflow: hidden;
}
td p { margin: 1px 0; }
.num-prefix { margin-right: 0.3em; }
.htab { display: inline-block; min-width: 2em; }
.hwp-page-break { page-break-after: always; height: 0; margin: 0; }
@media print { .hwp-page-break { height: 0; } }
@media screen { .hwp-page-break { height: 20px; } }
.hwp-header { border-bottom: 1px solid #ccc; padding-bottom: 4pt; margin-bottom: 8pt; }
.hwp-footer { border-top: 1px solid #ccc; padding-top: 4pt; margin-top: 8pt; }
.hwp-footnotes { border-top: 1px solid #999; margin-top: 12pt; padding-top: 6pt; font-size: 9pt; }
.hwp-footnote { margin: 2pt 0; }
.hwp-endnotes { border-top: 2px solid #999; margin-top: 16pt; padding-top: 8pt; font-size: 9pt; }
.hwp-textbox { border: 1px solid #ccc; padding: 4pt 6pt; margin: 4px 0; display: inline-block; vertical-align: top; }
.hwp-equation { margin: 4px 0; padding: 4pt; font-family: 'Cambria Math', 'Times New Roman', serif; font-style: italic; text-align: center; }
.hwp-equation code { font-style: normal; background: #f5f5f5; padding: 2pt 4pt; border-radius: 2px; }
.hwp-drawing { display: block; margin: 4px auto; }
ruby { ruby-position: over; }
ruby.below { ruby-position: under; }
rt { font-size: 0.5em; }
",
    );

    // Generate char shape CSS classes
    for (i, cs) in doc_info.char_shapes.iter().enumerate() {
        let size_pt = cs.font_sizes[0] as f64 / 100.0;

        let (r, g, b) = colorref_to_rgb(cs.text_color);

        let _ = write!(html, ".cs{} {{ font-size: {:.1}pt;", i, size_pt);
        if cs.bold {
            html.push_str(" font-weight: bold;");
        }
        if cs.italic {
            html.push_str(" font-style: italic;");
        }
        // Text decoration: combine underline + strikeout with colors
        let has_underline = cs.underline;
        let has_strikeout = cs.strikeout;
        if has_underline || has_strikeout {
            let mut decorations = Vec::new();
            if has_underline { decorations.push("underline"); }
            if has_strikeout { decorations.push("line-through"); }
            let _ = write!(html, " text-decoration: {};", decorations.join(" "));
            // Use underline color if set, otherwise strikeout color
            let deco_color = if has_underline && cs.underline_color != 0 {
                cs.underline_color
            } else if has_strikeout && cs.strikeout_color != 0 {
                cs.strikeout_color
            } else {
                0
            };
            if deco_color != 0 {
                let (dr, dg, db) = colorref_to_rgb(deco_color);
                let _ = write!(html, " text-decoration-color: rgb({},{},{});", dr, dg, db);
            }
        }
        if cs.superscript {
            html.push_str(" vertical-align: super; font-size: 0.7em;");
        }
        if cs.subscript {
            html.push_str(" vertical-align: sub; font-size: 0.7em;");
        }
        if cs.letter_spacing != 0 {
            // Letter spacing is percentage of font size → convert to em
            let _ = write!(html, " letter-spacing: {:.2}em;", cs.letter_spacing as f64 / 100.0);
        }
        // Width ratio (장평): font horizontal scaling, KR group (index 0)
        if cs.width_ratios[0] != 100 {
            let _ = write!(html, " font-stretch: {}%;", cs.width_ratios[0]);
        }
        if cs.emphasis {
            html.push_str(" text-emphasis: dot; -webkit-text-emphasis: dot;");
        }
        if cs.text_color != 0 {
            let _ = write!(html, " color: rgb({},{},{});", r, g, b);
        }

        // Font family: resolve per-language font names using ID_MAPPINGS offsets
        // Include both Korean (group 0) and English (group 1) fonts for proper fallback
        {
            let offsets = &doc_info.face_name_offsets;
            let mut fonts: Vec<String> = Vec::new();
            // Collect unique font names from KR and EN groups (indices 0 and 1)
            for &lang in &[0usize, 1] {
                let global_id = offsets[lang] + cs.face_name_ids[lang] as usize;
                if global_id < doc_info.face_names.len() {
                    let name = &doc_info.face_names[global_id].name;
                    if !name.is_empty() && !fonts.iter().any(|f| f == name) {
                        fonts.push(name.clone());
                    }
                }
            }
            if !fonts.is_empty() {
                let font_list: Vec<String> = fonts.iter().map(|n| format!("'{}'", escape_css(n))).collect();
                let _ = write!(html, " font-family: {}, sans-serif;", font_list.join(", "));
            }
        }

        html.push_str(" }\n");
    }

    // Para shape CSS classes
    for (i, ps) in doc_info.para_shapes.iter().enumerate() {
        let _ = write!(html, ".ps{} {{", i);
        match ps.alignment {
            Alignment::Left => html.push_str(" text-align: left;"),
            Alignment::Right => html.push_str(" text-align: right;"),
            Alignment::Center => html.push_str(" text-align: center;"),
            Alignment::Justify | Alignment::Distribute | Alignment::DistributeSpace => {
                html.push_str(" text-align: justify;")
            }
        }
        // Hanging indent: HWP body at left_margin, first line at left_margin+indent.
        // CSS: margin-left for body position, text-indent for first line offset.
        if ps.indent < 0 {
            let effective_left = ps.left_margin + ps.indent;
            if effective_left >= 0 {
                // Normal case: first line still within content area
                if ps.left_margin != 0 {
                    let _ = write!(html, " margin-left: {:.2}pt;", hwpunit_to_pt(ps.left_margin));
                }
                let _ = write!(html, " text-indent: {:.2}pt;", hwpunit_to_pt(ps.indent));
            } else {
                // First line would go past position 0 — clamp to 0.
                // Body at left_margin, first line at 0 (= -left_margin offset from body).
                if ps.left_margin != 0 {
                    let _ = write!(html, " margin-left: {:.2}pt;", hwpunit_to_pt(ps.left_margin));
                    let _ = write!(html, " text-indent: {:.2}pt;", hwpunit_to_pt(-ps.left_margin));
                }
                // If left_margin is 0, both body and first line are at 0 — nothing to emit.
            }
        } else {
            if ps.left_margin != 0 {
                let _ = write!(html, " margin-left: {:.2}pt;", hwpunit_to_pt(ps.left_margin));
            }
            if ps.indent != 0 {
                let _ = write!(html, " text-indent: {:.2}pt;", hwpunit_to_pt(ps.indent));
            }
        }
        if ps.right_margin != 0 {
            let _ = write!(
                html,
                " margin-right: {:.2}pt;",
                hwpunit_to_pt(ps.right_margin)
            );
        }
        if ps.spacing_top != 0 {
            let _ = write!(html, " margin-top: {:.2}pt;", hwpunit_to_pt(ps.spacing_top));
        }
        if ps.spacing_bottom != 0 {
            let _ = write!(html, " margin-bottom: {:.2}pt;", hwpunit_to_pt(ps.spacing_bottom));
        }
        // Line spacing
        match ps.line_spacing_type {
            0 => {
                // Percentage of font size (글자에 따라)
                if ps.line_spacing > 0 && ps.line_spacing != 160 {
                    let _ = write!(html, " line-height: {}%;", ps.line_spacing);
                }
            }
            1 => {
                // Fixed value in HWPUNIT
                if ps.line_spacing > 0 {
                    let _ = write!(
                        html,
                        " line-height: {:.1}pt;",
                        hwpunit_to_pt(ps.line_spacing)
                    );
                }
            }
            _ => {} // types 2 (margin only) and 3 (minimum) - skip
        }
        // Paragraph border/fill from BorderFill reference
        if ps.border_fill_id > 0 {
            let bf_idx = (ps.border_fill_id - 1) as usize;
            if let Some(bf) = doc_info.border_fills.get(bf_idx) {
                // Borders
                let sides = ["left", "right", "top", "bottom"];
                for (si, &side) in sides.iter().enumerate() {
                    let btype = bf.border_types[si];
                    if btype != 0 {
                        let bwidth = bf.border_widths[si];
                        let css_width = border_width_to_px(bwidth);
                        let css_style = border_type_to_css(btype);
                        let c = bf.border_colors[si];
                        let (r, g, b) = ((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8);
                        let _ = write!(html, " border-{}: {:.1}px {} rgb({},{},{});", side, css_width, css_style, r, g, b);
                    }
                }
                // Border spacing (padding)
                if ps.border_spacing.iter().any(|&s| s != 0) {
                    let _ = write!(html, " padding: {:.1}pt {:.1}pt {:.1}pt {:.1}pt;",
                        ps.border_spacing[2] as f64 / 100.0, // top
                        ps.border_spacing[1] as f64 / 100.0, // right
                        ps.border_spacing[3] as f64 / 100.0, // bottom
                        ps.border_spacing[0] as f64 / 100.0, // left
                    );
                }
                // Fill background (solid, gradient, or image)
                render_fill_background(html, &bf.fill, doc);
            }
        }
        html.push_str(" }\n");
    }

    html.push_str("</style>\n</head>\n");
}

fn render_paragraph(html: &mut String, para: &Paragraph, doc: &HwpDocument, num_state: &mut NumberingState, cell_width: u32) {
    let doc_info = &doc.doc_info;
    // Insert auto-numbers into text at their positions
    let text = if para.auto_numbers.is_empty() {
        para.text.trim_end_matches('\n').to_string()
    } else {
        let chars: Vec<char> = para.text.trim_end_matches('\n').chars().collect();
        let mut result = String::new();
        let mut pos = 0;
        for an in &para.auto_numbers {
            let insert_pos = an.char_pos.min(chars.len());
            if pos < insert_pos {
                result.extend(&chars[pos..insert_pos]);
            }
            result.push_str(&an.text);
            pos = insert_pos;
        }
        if pos < chars.len() {
            result.extend(&chars[pos..]);
        }
        result
    };
    let text = text.trim_end_matches('\n');

    let ps_class = format!("ps{}", para.para_shape_id);
    let ps_idx = para.para_shape_id as usize;

    // Get numbering prefix if applicable
    let prefix = if ps_idx < doc_info.para_shapes.len() {
        let ps = &doc_info.para_shapes[ps_idx];
        get_numbering_prefix(ps, doc_info, num_state)
    } else {
        String::new()
    };

    // When inside a table cell, clamp paragraph margins so they don't exceed cell width.
    // HWP margins are page-relative; large values (e.g. 603pt) overflow narrow cells.
    let cell_style = if cell_width > 0 && ps_idx < doc_info.para_shapes.len() {
        let ps = &doc_info.para_shapes[ps_idx];
        let cw = cell_width as i32;
        let mut s = String::new();
        // Clamp: left + right must not exceed cell width (leave at least 25% for content)
        let max_margins = (cw as f64 * 0.75) as i32;
        let total = ps.left_margin + ps.right_margin;
        if total > max_margins && total > 0 {
            // Scale both margins proportionally to fit
            let scale = max_margins as f64 / total as f64;
            let left = (ps.left_margin as f64 * scale) as i32;
            let right = (ps.right_margin as f64 * scale) as i32;
            if left != 0 {
                let _ = write!(s, "margin-left:{:.2}pt;", hwpunit_to_pt(left));
            }
            if right != 0 {
                let _ = write!(s, "margin-right:{:.2}pt;", hwpunit_to_pt(right));
            }
        }
        // Clamp indent so first line doesn't go outside cell
        if ps.indent != 0 {
            let effective_left = ps.left_margin + ps.indent;
            if effective_left < 0 || effective_left > cw {
                let clamped = effective_left.max(0).min(cw - ps.right_margin);
                let new_indent = clamped - ps.left_margin;
                let _ = write!(s, "text-indent:{:.2}pt;", hwpunit_to_pt(new_indent));
            }
        }
        s
    } else {
        String::new()
    };
    let style_attr = if cell_style.is_empty() {
        String::new()
    } else {
        format!(" style=\"{}\"", cell_style)
    };

    let has_floating = !para.floating.is_empty();

    // If this paragraph anchors floating objects, open a position:relative container.
    // Inside table cells (cell_width > 0): use explicit height so content isn't clipped.
    // In main flow: no height — children overflow to overlap subsequent content (like Hancom).
    if has_floating {
        if cell_width > 0 {
            let mut max_bottom: f64 = 0.0;
            for item in &para.floating {
                let (pos, h) = match item {
                    ContentItem::Picture(p) => (&p.position, p.height),
                    ContentItem::TextBox(tb) => (&tb.position, tb.height),
                    ContentItem::Equation(eq) => (&eq.position, eq.height),
                    ContentItem::Drawing(d) => (&d.position, d.height),
                    _ => continue,
                };
                let bottom = pos.vert_offset.max(0) as f64 / 100.0 + h as f64 / 100.0;
                if bottom > max_bottom {
                    max_bottom = bottom;
                }
            }
            let _ = write!(html, "<div style=\"position:relative;height:{:.1}pt;\">\n", max_bottom);
        } else {
            html.push_str("<div style=\"position:relative;\">\n");
        }
    }

    if text.is_empty() && prefix.is_empty() {
        if !has_floating {
            let _ = write!(html, "<p class=\"empty {}\"{}>&nbsp;</p>\n", ps_class, style_attr);
        }
        // If has_floating, skip the empty <p> — the container is the anchor
    } else {
        // Apply ruby annotations to text if present
        let text = if para.rubies.is_empty() {
            text.to_string()
        } else {
            apply_ruby_annotations(text, &para.rubies)
        };
        let text = &text;

        // If we have char shape runs, render with spans
        if para.char_shapes.len() > 1 {
            let _ = write!(html, "<p class=\"{}\"{}>\n", ps_class, style_attr);
            if !prefix.is_empty() {
                let _ = write!(html, "<span class=\"num-prefix\">{}</span>", escape_html(&prefix));
            }
            render_text_with_runs(html, text, &para.char_shapes, &para.hyperlinks);
            html.push_str("</p>\n");
        } else {
            let cs_class = format!("cs{}", para.char_shape_id);
            let rendered_text = render_text_with_hyperlinks(text, &para.hyperlinks);
            if prefix.is_empty() {
                let _ = write!(
                    html,
                    "<p class=\"{} {}\"{}>{}</p>\n",
                    ps_class, cs_class, style_attr, rendered_text
                );
            } else {
                let _ = write!(
                    html,
                    "<p class=\"{} {}\"{}><span class=\"num-prefix\">{}</span>{}</p>\n",
                    ps_class, cs_class, style_attr, escape_html(&prefix), rendered_text
                );
            }
        }
    }

    // Render floating objects anchored to this paragraph
    if has_floating {
        for item in &para.floating {
            let (pos, w, h) = match item {
                ContentItem::Picture(p) => (&p.position, p.width, p.height),
                ContentItem::TextBox(tb) => (&tb.position, tb.width, tb.height),
                ContentItem::Equation(eq) => (&eq.position, eq.width, eq.height),
                ContentItem::Drawing(d) => (&d.position, d.width, d.height),
                _ => continue,
            };
            let left = pos.horiz_offset.max(0) as f64 / 100.0;
            let top = pos.vert_offset.max(0) as f64 / 100.0;
            let z = pos.z_order;

            match item {
                ContentItem::Picture(pic) => {
                    render_picture_positioned(html, pic, doc, left, top, z);
                }
                ContentItem::TextBox(tb) => {
                    render_textbox_positioned(html, tb, doc, num_state, left, top, z);
                }
                ContentItem::Equation(eq) => {
                    let w = w as f64 / 100.0;
                    let h = h as f64 / 100.0;
                    let _ = write!(
                        html,
                        "<div style=\"position:absolute;left:{:.1}pt;top:{:.1}pt;width:{:.1}pt;height:{:.1}pt;z-index:{};\" class=\"hwp-equation\" title=\"{}\"><code>{}</code></div>\n",
                        left, top, w, h, z, escape_html_attr(&eq.script), escape_html(&eq.script)
                    );
                }
                ContentItem::Drawing(d) => {
                    render_drawing_positioned(html, d, left, top, z);
                }
                _ => {}
            }
        }
        html.push_str("</div>\n");
    }
}

/// End of hyperlink `i`: its field end if known, else the next link's start,
/// else the end of the paragraph.
pub(crate) fn hyperlink_end(hyperlinks: &[Hyperlink], i: usize, len: usize) -> usize {
    let fallback = if i + 1 < hyperlinks.len() { hyperlinks[i + 1].char_pos } else { len };
    hyperlinks[i].end_pos.unwrap_or(fallback).min(len)
}

/// Render text with hyperlinks applied (for simple single-run paragraphs).
fn render_text_with_hyperlinks(text: &str, hyperlinks: &[Hyperlink]) -> String {
    if hyperlinks.is_empty() {
        return escape_html(text);
    }

    let chars: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut pos = 0;

    for (i, link) in hyperlinks.iter().enumerate() {
        let link_start = link.char_pos.min(chars.len()).max(pos);
        let link_end = hyperlink_end(hyperlinks, i, chars.len()).max(link_start);

        // Text before link
        if pos < link_start {
            let segment: String = chars[pos..link_start].iter().collect();
            result.push_str(&escape_html(&segment));
        }

        // Link text
        if link_start < link_end {
            let link_text: String = chars[link_start..link_end].iter().collect();
            match safe_url(&link.url) {
                Some(url) => {
                    let _ = write!(
                        result,
                        "<a href=\"{}\" target=\"_blank\">{}</a>",
                        escape_html_attr(&url),
                        escape_html(&link_text)
                    );
                }
                None => result.push_str(&escape_html(&link_text)),
            }
        }
        pos = link_end;
    }

    // Remaining text after last link
    if pos < chars.len() {
        let segment: String = chars[pos..].iter().collect();
        result.push_str(&escape_html(&segment));
    }

    result
}

pub(crate) fn get_numbering_prefix(ps: &ParaShape, doc_info: &DocInfo, num_state: &mut NumberingState) -> String {
    match ps.head_type {
        1 | 2 => {
            // Outline or numbering
            // Numbering ids in the file are 1-based. Outline paragraphs use the
            // section's outline numbering, which is the first numbering in
            // practice, so their own id (usually 0) is ignored.
            let num_id = if ps.head_type == 1 { 1 } else { ps.numbering_id };
            let level = ps.head_level as usize;
            let numbering = doc_info.numberings.get((num_id as usize).wrapping_sub(1));

            let count = num_state.advance(num_id, level);

            if let Some(num) = numbering {
                if let Some(nlevel) = num.levels.get(level) {
                    // Replace ^N in format string with formatted number
                    let mut result = String::new();
                    let mut chars = nlevel.format_string.chars().peekable();
                    while let Some(c) = chars.next() {
                        if c == '^' {
                            if let Some(&next) = chars.peek() {
                                if next.is_ascii_digit() {
                                    chars.next(); // consume digit
                                    // ^N means show counter for level N (1-based in format)
                                    let ref_level = (next as u8 - b'0') as usize;
                                    if ref_level >= 1 {
                                        let ref_count = if ref_level - 1 == level {
                                            count
                                        } else {
                                            num_state.get(num_id, ref_level - 1)
                                        };
                                        let ref_fmt = num.levels.get(ref_level - 1)
                                            .map(|l| l.format_type)
                                            .unwrap_or(0);
                                        result.push_str(&format_number(ref_count, ref_fmt));
                                    }
                                } else if next == 'n' || next == 'N' {
                                    chars.next();
                                    // ^n / ^N = level path
                                    for l in 0..=level {
                                        if l > 0 { result.push('.'); }
                                        let c = num_state.get(num_id, l);
                                        let fmt = num.levels.get(l).map(|nl| nl.format_type).unwrap_or(0);
                                        result.push_str(&format_number(c, fmt));
                                    }
                                    if next == 'N' { result.push('.'); }
                                } else {
                                    result.push(c);
                                }
                            } else {
                                result.push(c);
                            }
                        } else {
                            result.push(c);
                        }
                    }
                    return format!("{} ", result);
                }
            }
            // Fallback: just show the number
            format!("{}. ", count)
        }
        3 => {
            // Bullet
            let bullet_id = ps.numbering_id as usize;
            if let Some(bullet) = doc_info.bullets.get(bullet_id.wrapping_sub(1)) {
                format!("{} ", bullet.bullet_char)
            } else {
                "- ".to_string()
            }
        }
        _ => String::new(),
    }
}

/// Apply ruby annotations to text, returning HTML with <ruby> elements.
/// Ruby annotations are pre-escaped and injected directly into the text.
fn apply_ruby_annotations(text: &str, rubies: &[RubyText]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut pos = 0;

    for ruby in rubies {
        let ruby_pos = ruby.char_pos.min(chars.len());

        // Text before this ruby
        if pos < ruby_pos {
            let segment: String = chars[pos..ruby_pos].iter().collect();
            result.push_str(&segment);
        }

        // The main_text from the ruby may be empty (inline control replaces text position).
        // If main_text is non-empty, use it; otherwise use a single char from the text stream.
        let base = if !ruby.main_text.is_empty() {
            ruby.main_text.clone()
        } else if ruby_pos < chars.len() {
            chars[ruby_pos].to_string()
        } else {
            String::new()
        };

        // Build ruby HTML inline marker (will be escaped by caller when used with escape_html)
        // We use zero-width markers that the escape_html function will pass through.
        // Actually, since the text goes through escape_html later, we need a different approach:
        // Inject raw HTML markers. But since render_text_with_hyperlinks calls escape_html,
        // we need to handle this carefully.
        // Solution: Use Unicode private-use chars as markers, then replace after escaping.
        // Simpler: just build the ruby HTML directly since we own the text.
        result.push('\u{FFFE}'); // start marker
        result.push_str(&base);
        result.push('\u{FFFF}'); // separator
        result.push_str(&ruby.sub_text);
        result.push('\u{FFFE}'); // end marker

        // Advance past the main text in the source
        if ruby.main_text.is_empty() && ruby_pos < chars.len() {
            pos = ruby_pos + 1;
        } else {
            pos = ruby_pos;
        }
    }

    // Remaining text
    if pos < chars.len() {
        let segment: String = chars[pos..].iter().collect();
        result.push_str(&segment);
    }

    result
}

fn render_text_with_runs(html: &mut String, text: &str, runs: &[TextRun], hyperlinks: &[Hyperlink]) {
    let chars: Vec<char> = text.chars().collect();

    // Build a set of hyperlink ranges for quick lookup
    let link_ranges: Vec<(usize, usize, Option<String>)> = hyperlinks.iter().enumerate().map(|(i, link)| {
        let start = link.char_pos.min(chars.len());
        (start, hyperlink_end(hyperlinks, i, chars.len()), safe_url(&link.url))
    }).collect();

    for (i, run) in runs.iter().enumerate() {
        let start = run.start_pos as usize;
        let end = if i + 1 < runs.len() {
            runs[i + 1].start_pos as usize
        } else {
            chars.len()
        };

        let start = start.min(chars.len());
        let end = end.min(chars.len());
        if start >= end {
            continue;
        }

        let segment: String = chars[start..end].iter().collect();
        if segment.is_empty() {
            continue;
        }

        // Check if this segment falls within a hyperlink range
        let link_url = link_ranges.iter().find(|(ls, le, _)| start >= *ls && start < *le).and_then(|(_, _, url)| url.as_deref());

        if let Some(url) = link_url {
            let _ = write!(
                html,
                "<a href=\"{}\" target=\"_blank\"><span class=\"cs{}\">{}</span></a>",
                escape_html_attr(url),
                run.char_shape_id,
                escape_html(&segment)
            );
        } else {
            let _ = write!(
                html,
                "<span class=\"cs{}\">{}</span>",
                run.char_shape_id,
                escape_html(&segment)
            );
        }
    }
}

fn render_picture(html: &mut String, pic: &Picture, doc: &HwpDocument) {
    let idx = pic.bin_data_id.saturating_sub(1) as usize;
    let image = doc.images.get(idx);

    if let Some(img) = image {
        if img.data.is_empty() {
            return;
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(&img.data);
        let width_pt = pic.width as f64 / 100.0;
        let height_pt = pic.height as f64 / 100.0;
        let _ = write!(
            html,
            "<div style=\"text-align:center;margin:4px 0;\"><img src=\"data:{};base64,{}\" style=\"max-width:100%;width:{:.1}pt;height:{:.1}pt;\" alt=\"\"></div>\n",
            img.mime_type, b64, width_pt, height_pt
        );
    }
}

fn render_textbox(html: &mut String, tb: &TextBox, doc: &HwpDocument, num_state: &mut NumberingState) {
    let width_pt = tb.width as f64 / 100.0;
    let _ = write!(
        html,
        "<div class=\"hwp-textbox\" style=\"max-width:{:.1}pt;\">\n",
        width_pt
    );
    render_content_list(html, &tb.content, doc, num_state);
    html.push_str("</div>\n");
}

fn render_equation(html: &mut String, eq: &Equation) {
    let _ = write!(
        html,
        "<div class=\"hwp-equation\" title=\"{}\"><code>{}</code></div>\n",
        escape_html_attr(&eq.script),
        escape_html(&eq.script)
    );
}

fn render_drawing(html: &mut String, d: &Drawing) {
    let width_pt = d.width as f64 / 100.0;
    let height_pt = d.height as f64 / 100.0;
    let _ = write!(
        html,
        "<svg class=\"hwp-drawing\" width=\"{:.1}\" height=\"{:.1}\" viewBox=\"0 0 {:.1} {:.1}\" xmlns=\"http://www.w3.org/2000/svg\">\n",
        width_pt, height_pt, width_pt, height_pt
    );
    match d.shape_type {
        DrawingType::Line => {
            let _ = write!(html, "  <line x1=\"0\" y1=\"0\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#000\" stroke-width=\"1\"/>\n", width_pt, height_pt);
        }
        DrawingType::Rectangle => {
            let _ = write!(html, "  <rect x=\"0.5\" y=\"0.5\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>\n", width_pt - 1.0, height_pt - 1.0);
        }
        DrawingType::Ellipse => {
            let _ = write!(html, "  <ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>\n",
                width_pt / 2.0, height_pt / 2.0, width_pt / 2.0 - 0.5, height_pt / 2.0 - 0.5);
        }
        DrawingType::Arc => {
            let rx = width_pt / 2.0;
            let ry = height_pt / 2.0;
            let _ = write!(html, "  <path d=\"M {:.1} {:.1} A {:.1} {:.1} 0 0 1 {:.1} {:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>\n",
                0.5, ry, rx - 0.5, ry - 0.5, width_pt - 0.5, ry);
        }
        DrawingType::Polygon => {
            // Default: diamond shape as placeholder
            let _ = write!(html, "  <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>\n",
                width_pt / 2.0, 0.5, width_pt - 0.5, height_pt / 2.0, width_pt / 2.0, height_pt - 0.5, 0.5, height_pt / 2.0);
        }
        DrawingType::Curve => {
            let _ = write!(html, "  <path d=\"M 0.5 {:.1} C {:.1} 0.5, {:.1} 0.5, {:.1} {:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>\n",
                height_pt - 0.5, width_pt / 3.0, width_pt * 2.0 / 3.0, width_pt - 0.5, height_pt - 0.5);
        }
    }
    html.push_str("</svg>\n");
}

fn render_picture_positioned(html: &mut String, pic: &Picture, doc: &HwpDocument, left: f64, top: f64, z: i32) {
    let idx = pic.bin_data_id.saturating_sub(1) as usize;
    if let Some(img) = doc.images.get(idx) {
        if img.data.is_empty() {
            return;
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(&img.data);
        let w = pic.width as f64 / 100.0;
        let h = pic.height as f64 / 100.0;
        let _ = write!(
            html,
            "<div style=\"position:absolute;left:{:.1}pt;top:{:.1}pt;width:{:.1}pt;height:{:.1}pt;z-index:{};\"><img src=\"data:{};base64,{}\" style=\"width:100%;height:100%;\" alt=\"\"></div>\n",
            left, top, w, h, z, img.mime_type, b64
        );
    }
}

fn render_textbox_positioned(html: &mut String, tb: &TextBox, doc: &HwpDocument, num_state: &mut NumberingState, left: f64, top: f64, z: i32) {
    let w = tb.width as f64 / 100.0;
    let h = tb.height as f64 / 100.0;
    let _ = write!(
        html,
        "<div class=\"hwp-textbox\" style=\"position:absolute;left:{:.1}pt;top:{:.1}pt;width:{:.1}pt;height:{:.1}pt;z-index:{};padding:4pt 6pt;\">\n",
        left, top, w, h, z
    );
    render_content_list(html, &tb.content, doc, num_state);
    html.push_str("</div>\n");
}

fn render_drawing_positioned(html: &mut String, d: &Drawing, left: f64, top: f64, z: i32) {
    let width_pt = d.width as f64 / 100.0;
    let height_pt = d.height as f64 / 100.0;
    let _ = write!(
        html,
        "<svg class=\"hwp-drawing\" style=\"position:absolute;left:{:.1}pt;top:{:.1}pt;z-index:{};\" width=\"{:.1}\" height=\"{:.1}\" viewBox=\"0 0 {:.1} {:.1}\" xmlns=\"http://www.w3.org/2000/svg\">\n",
        left, top, z, width_pt, height_pt, width_pt, height_pt
    );
    match d.shape_type {
        DrawingType::Line => {
            let _ = write!(html, "  <line x1=\"0\" y1=\"0\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#000\" stroke-width=\"1\"/>\n", width_pt, height_pt);
        }
        DrawingType::Rectangle => {
            let _ = write!(html, "  <rect x=\"0.5\" y=\"0.5\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>\n", width_pt - 1.0, height_pt - 1.0);
        }
        DrawingType::Ellipse => {
            let _ = write!(html, "  <ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"1\"/>\n",
                width_pt / 2.0, height_pt / 2.0, width_pt / 2.0 - 0.5, height_pt / 2.0 - 0.5);
        }
        _ => {
            let _ = write!(html, "  <rect x=\"0.5\" y=\"0.5\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"#ccc\" stroke-width=\"1\" stroke-dasharray=\"4\"/>\n", width_pt - 1.0, height_pt - 1.0);
        }
    }
    html.push_str("</svg>\n");
}

fn render_table(html: &mut String, table: &Table, doc: &HwpDocument, num_state: &mut NumberingState) {
    let doc_info = &doc.doc_info;
    if table.cells.is_empty() {
        return;
    }

    html.push_str("<table>\n");

    let rows = table.row_count as usize;
    let cols = table.col_count as usize;

    // Track which cells are covered by rowspan/colspan
    let mut covered = vec![vec![false; cols]; rows];

    // Sort cells by row then col
    let mut sorted_cells: Vec<&Cell> = table.cells.iter().collect();
    sorted_cells.sort_by(|a, b| a.row.cmp(&b.row).then(a.col.cmp(&b.col)));

    // Mark covered cells
    for cell in &sorted_cells {
        let r = cell.row as usize;
        let c = cell.col as usize;
        for dr in 0..cell.row_span as usize {
            for dc in 0..cell.col_span as usize {
                let rr = r + dr;
                let cc = c + dc;
                if rr < rows && cc < cols && (dr > 0 || dc > 0) {
                    covered[rr][cc] = true;
                }
            }
        }
    }

    // Build per-column width map: prefer cells with colspan=1
    let mut col_widths: Vec<u32> = vec![0; cols];
    // First pass: use cells with colspan=1 (exact width)
    for cell in &sorted_cells {
        let c = cell.col as usize;
        if cell.col_span == 1 && c < cols && col_widths[c] == 0 {
            col_widths[c] = cell.width;
        }
    }
    // Second pass: fill gaps from merged cells (divide width by colspan)
    for cell in &sorted_cells {
        let c = cell.col as usize;
        let span = cell.col_span as usize;
        if span > 1 && c + span <= cols {
            let per_col = cell.width / span as u32;
            for i in 0..span {
                if col_widths[c + i] == 0 {
                    col_widths[c + i] = per_col;
                }
            }
        }
    }

    let total_width: u32 = col_widths.iter().sum();
    if total_width > 0 {
        html.push_str("<colgroup>");
        for &w in &col_widths {
            let pct = (w as f64 / total_width as f64) * 100.0;
            let _ = write!(html, "<col style=\"width:{:.1}%\">", pct);
        }
        html.push_str("</colgroup>\n");
    }

    for row in 0..rows {
        // Row heights come from the cells themselves; the TABLE record's
        // per-row values are cell counts, so they are not used here.
        html.push_str("<tr>\n");

        for cell in &sorted_cells {
            if cell.row as usize != row {
                continue;
            }
            let c = cell.col as usize;
            if c < cols && covered[row][c] {
                continue;
            }

            html.push_str("  <td");
            if cell.col_span > 1 {
                let _ = write!(html, " colspan=\"{}\"", cell.col_span);
            }
            if cell.row_span > 1 {
                let _ = write!(html, " rowspan=\"{}\"", cell.row_span);
            }

            // Build inline style
            let mut style = String::new();

            // Cell padding from margins [left, right, top, bottom]
            let pad_left = cell.margins[0] as f64 / 100.0;
            let pad_right = cell.margins[1] as f64 / 100.0;
            let pad_top = cell.margins[2] as f64 / 100.0;
            let pad_bottom = cell.margins[3] as f64 / 100.0;
            let _ = write!(
                style,
                "padding:{:.1}pt {:.1}pt {:.1}pt {:.1}pt;",
                pad_top, pad_right, pad_bottom, pad_left
            );

            // Cell height
            if cell.height > 0 {
                let h_pt = cell.height as f64 / 100.0;
                let _ = write!(style, "height:{:.1}pt;", h_pt);
            }

            // Vertical alignment from LIST_HEADER (Table 65, bits 5-6)
            match cell.vert_align {
                1 => style.push_str("vertical-align:middle;"),
                2 => style.push_str("vertical-align:bottom;"),
                _ => {} // 0=top is the CSS default for td
            }

            // Cell borders from BorderFill
            if cell.border_fill_id > 0 {
                let bf_idx = (cell.border_fill_id - 1) as usize;
                if let Some(bf) = doc_info.border_fills.get(bf_idx) {
                    render_cell_borders(&mut style, bf);
                    render_fill_background(&mut style, &bf.fill, doc);
                }
            } else {
                // Fallback: thin black border
                style.push_str("border:1px solid #000;");
            }

            if !style.is_empty() {
                let _ = write!(html, " style=\"{}\"", style);
            }
            html.push_str(">\n");

            // Render cell content
            if cell.content.is_empty() {
                html.push_str("&nbsp;");
            } else {
                render_content_list_ctx(html, &cell.content, doc, num_state, cell.width);
            }

            html.push_str("\n  </td>\n");
        }

        html.push_str("</tr>\n");
    }

    html.push_str("</table>\n");
}

/// Render fill background from FillInfo into CSS.
fn render_fill_background(style: &mut String, fill: &FillInfo, doc: &HwpDocument) {
    // Gradient fill takes priority for background-image
    if let Some(ref grad) = fill.gradient {
        if grad.colors.len() >= 2 {
            let css_grad = render_gradient_css(grad);
            if !css_grad.is_empty() {
                let _ = write!(style, "background:{};", css_grad);
                return;
            }
        }
    }

    // Image fill
    if let Some(ref img) = fill.image_fill {
        if img.bin_item_id > 0 {
            let idx = img.bin_item_id.saturating_sub(1) as usize;
            if let Some(image) = doc.images.get(idx) {
                if !image.data.is_empty() {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&image.data);
                    let _ = write!(style, "background-image:url(data:{};base64,{});", image.mime_type, b64);
                    // Image fill type determines sizing
                    match img.fill_type {
                        5 => { style.push_str("background-size:100% 100%;background-repeat:no-repeat;"); }
                        6 => { style.push_str("background-size:auto;background-repeat:no-repeat;background-position:center;"); }
                        _ => { style.push_str("background-repeat:repeat;"); } // tile modes (0-4)
                    }
                    return;
                }
            }
        }
    }

    // Solid fill fallback
    if let Some(color) = fill.solid_color {
        if color != 0x00FFFFFF && color != 0 {
            let (r, g, b) = colorref_to_rgb(color);
            let _ = write!(style, "background-color:rgb({},{},{});", r, g, b);
        }
    }
}

/// Render a gradient fill as a CSS gradient string.
fn render_gradient_css(grad: &GradientFill) -> String {
    let color_stops: Vec<String> = grad.colors.iter().enumerate().map(|(i, &c)| {
        let (r, g, b) = colorref_to_rgb(c);
        if !grad.positions.is_empty() && i < grad.positions.len() {
            // Positions are in percentage (0-100)
            format!("rgb({},{},{}) {}%", r, g, b, grad.positions[i])
        } else if grad.colors.len() == 2 {
            // Two colors: 0% and 100% implicitly
            format!("rgb({},{},{})", r, g, b)
        } else {
            // Evenly distributed
            let pct = if grad.colors.len() > 1 {
                (i as f64 / (grad.colors.len() - 1) as f64) * 100.0
            } else { 0.0 };
            format!("rgb({},{},{}) {:.0}%", r, g, b, pct)
        }
    }).collect();

    let stops = color_stops.join(",");
    match grad.gradient_type {
        1 => format!("linear-gradient({}deg,{})", grad.angle, stops),
        2 => format!("radial-gradient(circle at {}% {}%,{})", grad.center_x, grad.center_y, stops),
        3 => format!("conic-gradient(from {}deg at {}% {}%,{})", grad.angle, grad.center_x, grad.center_y, stops),
        4 => {
            // Square gradient — approximate with linear
            format!("linear-gradient({}deg,{})", grad.angle, stops)
        }
        _ => format!("linear-gradient({}deg,{})", grad.angle, stops),
    }
}

/// Render per-side border styles from BorderFill into CSS.
/// HWP BorderFill array order per spec Table 23: left(0), right(1), top(2), bottom(3)
fn render_cell_borders(style: &mut String, bf: &BorderFill) {
    let mapping: [(&str, usize); 4] = [
        ("left", 0), ("right", 1), ("top", 2), ("bottom", 3),
    ];
    for (side, hwp_idx) in &mapping {
        let btype = bf.border_types[*hwp_idx];
        let bwidth = bf.border_widths[*hwp_idx];
        let bcolor = bf.border_colors[*hwp_idx];

        let css_style = border_type_to_css(btype);
        let css_width = border_width_to_px(bwidth);
        // CSS double/triple borders need total width = line + gap + line (≈ 3× line width).
        let css_width = match btype {
            8..=11 => (css_width * 3.0).max(3.0), // double/triple: at least 3px
            _ => css_width,
        };
        let (r, g, b) = colorref_to_rgb(bcolor);

        let _ = write!(
            style,
            "border-{}:{:.1}px {} rgb({},{},{});",
            side, css_width, css_style, r, g, b
        );
    }
}

/// Map HWP border line type to CSS border-style.
/// NOTE: Spec Table 25 starts at 0=solid, but actual binary data uses 0=none, 1=solid
/// (verified empirically: type=0 appears with zero colors on "no border" fills,
/// type=1 appears on normal table cell borders with black color).
fn border_type_to_css(btype: u8) -> &'static str {
    match btype {
        0 => "none",           // no border
        1 => "solid",          // 실선
        2 => "dashed",         // 긴 점선
        3 => "dotted",         // 점선
        4 => "dashed",         // -.-.-.
        5 => "dashed",         // -..-..-..
        6 => "dashed",         // longer dashes
        7 => "dotted",         // larger circles
        8 => "double",         // 2중선
        9 | 10 => "double",    // thin+thick / thick+thin
        11 => "double",        // thin+thick+thin 3중선
        12 | 13 => "solid",    // wave / double wave
        14..=17 => "ridge",    // 3D variants
        _ => "solid",
    }
}

/// Map HWP border width code (Table 26) to px.
/// Spec values are in mm; we convert to px (1mm ≈ 3.78px at 96dpi)
/// with rounding that preserves visual distinction between thin/thick borders.
fn border_width_to_px(code: u8) -> f64 {
    match code {
        0 => 1.0,    // 0.1mm — thinnest hairline
        1 => 1.0,    // 0.12mm — default thin border
        2 => 1.0,    // 0.15mm
        3 => 1.5,    // 0.2mm
        4 => 1.5,    // 0.25mm
        5 => 2.0,    // 0.3mm
        6 => 2.0,    // 0.4mm — "thick" outer border
        7 => 2.5,    // 0.5mm
        8 => 3.0,    // 0.6mm
        9 => 3.0,    // 0.7mm
        10 => 4.0,   // 1.0mm
        11 => 6.0,   // 1.5mm
        12 => 8.0,   // 2.0mm
        13 => 11.0,  // 3.0mm
        14 => 15.0,  // 4.0mm
        15 => 19.0,  // 5.0mm
        _ => 1.0,
    }
}

/// Convert HWPUNIT (1/7200 inch) to pt (1/72 inch)
fn hwpunit_to_pt(val: i32) -> f64 {
    val as f64 / 100.0
}

fn colorref_to_rgb(colorref: u32) -> (u8, u8, u8) {
    let r = (colorref & 0xFF) as u8;
    let g = ((colorref >> 8) & 0xFF) as u8;
    let b = ((colorref >> 16) & 0xFF) as u8;
    (r, g, b)
}

/// Escape text for HTML. Symbol font characters (Wingdings arrows, check
/// marks) are mapped to standard Unicode so they render without the font.
fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{FFFE}' => {
                // Ruby marker: collect base text until \u{FFFF}, then sub text until \u{FFFE}
                let mut base = String::new();
                while let Some(&nc) = chars.peek() {
                    if nc == '\u{FFFF}' { chars.next(); break; }
                    chars.next();
                    match nc {
                        '&' => base.push_str("&amp;"),
                        '<' => base.push_str("&lt;"),
                        '>' => base.push_str("&gt;"),
                        _ => base.push(map_symbol_pua(nc)),
                    }
                }
                let mut sub = String::new();
                while let Some(&nc) = chars.peek() {
                    if nc == '\u{FFFE}' { chars.next(); break; }
                    chars.next();
                    match nc {
                        '&' => sub.push_str("&amp;"),
                        '<' => sub.push_str("&lt;"),
                        '>' => sub.push_str("&gt;"),
                        _ => sub.push(map_symbol_pua(nc)),
                    }
                }
                let _ = write!(out, "<ruby>{}<rp>(</rp><rt>{}</rt><rp>)</rp></ruby>", base, sub);
            }
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("<br>"),
            '\t' => out.push_str("<span class=\"htab\"></span>"),
            _ => out.push(map_symbol_pua(c)),
        }
    }
    out
}

fn escape_html_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
