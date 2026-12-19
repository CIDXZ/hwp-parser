// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Plain text and Markdown output.
//!
//! Both walk the same document model as the HTML renderer and share its
//! numbering logic, so list numbers and outline numbers match the HTML.
//! Headers and footers are left out: they repeat on every printed page and
//! are mostly noise for search and LLM use.

use crate::html::{get_numbering_prefix, hyperlink_end, NumberingState};
use crate::model::*;
use crate::sanitize::safe_url;
use base64::Engine as _;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Text,
    Markdown,
}

/// Options for Markdown output.
#[derive(Clone, Copy, Debug, Default)]
pub struct MarkdownOptions {
    /// Embed pictures as base64 data URIs. Off by default, which writes a
    /// short `![image]()` placeholder instead and keeps the output small.
    pub embed_images: bool,
}

/// Render the document as plain text: one line per paragraph, table rows
/// as tab separated lines, footnotes listed at the end of each section.
pub fn render_text(doc: &HwpDocument) -> String {
    Renderer::new(doc, Mode::Text, MarkdownOptions::default()).render()
}

/// Render the document as GitHub flavoured Markdown.
pub fn render_markdown(doc: &HwpDocument, opts: MarkdownOptions) -> String {
    Renderer::new(doc, Mode::Markdown, opts).render()
}

struct Renderer<'a> {
    doc: &'a HwpDocument,
    mode: Mode,
    opts: MarkdownOptions,
    num: NumberingState,
    /// Footnote labels keep counting across sections so they stay unique.
    note_offset: usize,
    endnote_offset: usize,
    /// How many tables we are inside of.
    table_depth: usize,
}

#[derive(Clone, Copy, PartialEq, Default)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
}

impl<'a> Renderer<'a> {
    fn new(doc: &'a HwpDocument, mode: Mode, opts: MarkdownOptions) -> Self {
        Renderer { doc, mode, opts, num: NumberingState::new(), note_offset: 0, endnote_offset: 0, table_depth: 0 }
    }

    fn md(&self) -> bool {
        self.mode == Mode::Markdown
    }

    fn render(mut self) -> String {
        let mut blocks: Vec<String> = Vec::new();
        for section in &self.doc.sections {
            blocks.extend(self.items(&section.content, false));

            let mut notes = Vec::new();
            for (i, note) in section.footnotes.iter().enumerate() {
                let label = self.note_label(i + 1, false);
                notes.push(self.note_line(&label, &note.content));
            }
            for (i, note) in section.endnotes.iter().enumerate() {
                let label = self.note_label(i + 1, true);
                notes.push(self.note_line(&label, &note.content));
            }
            if !notes.is_empty() {
                blocks.push(notes.join(if self.md() { "\n\n" } else { "\n" }));
            }
            self.note_offset += section.footnotes.len();
            self.endnote_offset += section.endnotes.len();
        }
        let sep = if self.md() { "\n\n" } else { "\n" };
        let joined = blocks
            .into_iter()
            .filter(|b| !(self.md() && b.trim().is_empty()))
            .collect::<Vec<_>>()
            .join(sep);
        let mut out = collapse_blank_lines(&joined);
        out.push('\n');
        out
    }

    fn note_label(&self, number: usize, endnote: bool) -> String {
        if endnote {
            format!("e{}", self.endnote_offset + number)
        } else {
            format!("{}", self.note_offset + number)
        }
    }

    fn note_marker(&self, number: usize, endnote: bool) -> String {
        let label = self.note_label(number, endnote);
        if self.md() { format!("[^{}]", label) } else { format!("[{}]", label) }
    }

    fn note_line(&mut self, label: &str, content: &[ContentItem]) -> String {
        // Hancom starts each note body with an auto number showing the note's
        // own number. The label already says it, so drop that one.
        let mut content = content.to_vec();
        if let Some(ContentItem::Paragraph(p)) = content.first_mut() {
            if p.auto_numbers.first().is_some_and(|a| a.char_pos == 0) {
                p.auto_numbers.remove(0);
            }
        }
        let body = self.items(&content, true).join(" ");
        if self.md() {
            format!("[^{}]: {}", label, body.trim())
        } else {
            format!("[{}] {}", label, body.trim())
        }
    }

    /// Render a content list into blocks. `in_cell` flattens everything to
    /// single lines so the result can sit inside a table cell.
    fn items(&mut self, items: &[ContentItem], in_cell: bool) -> Vec<String> {
        let mut blocks = Vec::new();
        for item in items {
            match item {
                ContentItem::Paragraph(p) => {
                    blocks.push(self.paragraph(p, in_cell));
                    for f in &p.floating {
                        blocks.extend(self.items(std::slice::from_ref(f), in_cell));
                    }
                }
                ContentItem::Table(t) => blocks.push(self.table(t, in_cell)),
                ContentItem::TextBox(tb) => blocks.extend(self.items(&tb.content, in_cell)),
                ContentItem::Picture(pic) => {
                    if let Some(b) = self.picture(pic) {
                        blocks.push(b);
                    }
                }
                ContentItem::Equation(eq) => {
                    let s = eq.script.trim();
                    if !s.is_empty() {
                        blocks.push(match (self.md(), self.table_depth) {
                            (false, _) => s.to_string(),
                            (true, 0) => md_code(s),
                            // A bare "|" ends the cell, even inside a code span.
                            (true, _) => md_code(s).replace('|', "\\|"),
                        });
                    }
                }
                ContentItem::Drawing(_) => {}
            }
        }
        blocks
    }

    fn picture(&self, pic: &Picture) -> Option<String> {
        if !self.md() {
            return None;
        }
        let img = self.doc.images.get(pic.bin_data_id.saturating_sub(1) as usize)?;
        // Pictures that were not decoded still carry their MIME type.
        if img.data.is_empty() && img.mime_type.is_empty() {
            return None;
        }
        if self.opts.embed_images && img.mime_type.starts_with("image/") {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&img.data);
            Some(format!("![image](data:{};base64,{})", img.mime_type, b64))
        } else {
            Some("![image]()".to_string())
        }
    }

    fn paragraph(&mut self, para: &Paragraph, in_cell: bool) -> String {
        let ps = self.doc.doc_info.para_shapes.get(para.para_shape_id as usize);
        // Always ask for the prefix, even for empty paragraphs, so the
        // counters advance exactly as they do in the HTML output.
        let prefix = match ps {
            Some(ps) => get_numbering_prefix(ps, &self.doc.doc_info, &mut self.num),
            None => String::new(),
        };
        let body = drop_dangling_break(&self.inline(para, in_cell));
        if body.trim().is_empty() {
            return String::new();
        }
        if !self.md() {
            return format!("{}{}", prefix, body);
        }

        let (head_type, level) = ps.map(|p| (p.head_type, p.head_level as usize)).unwrap_or((0, 0));
        let one_line = !body.contains('\n');
        if !in_cell && head_type == 1 && one_line {
            let hashes = "#".repeat((level + 1).min(6));
            return format!("{} {}{}", hashes, escape_md(&prefix), body.trim());
        }
        if !in_cell && head_type == 3 {
            return format!("{}- {}", "  ".repeat(level.min(6)), body.trim_start());
        }
        let line = format!("{}{}", escape_md(&prefix), body);
        protect_line_start(&line)
    }

    /// Paragraph text with auto numbers, notes, ruby text, links and (for
    /// Markdown) bold / italic / strikethrough applied.
    fn inline(&self, para: &Paragraph, in_cell: bool) -> String {
        let chars: Vec<char> = para.text.trim_end_matches('\n').chars().collect();
        let n = chars.len();
        let md = self.md();

        // Text to insert before a given char index.
        let mut inserts: BTreeMap<usize, Vec<(String, bool)>> = BTreeMap::new(); // (text, already escaped)
        for an in &para.auto_numbers {
            inserts.entry(an.char_pos.min(n)).or_default().push((an.text.clone(), false));
        }
        for note in &para.notes {
            inserts.entry(note.char_pos.min(n)).or_default().push((self.note_marker(note.number, note.endnote), true));
        }
        for ruby in &para.rubies {
            let pos = ruby.char_pos.min(n);
            if ruby.sub_text.is_empty() {
                continue;
            }
            if ruby.main_text.is_empty() {
                inserts.entry((pos + 1).min(n)).or_default().push((format!("({})", ruby.sub_text), false));
            } else {
                inserts.entry(pos).or_default().push((format!("{}({})", ruby.main_text, ruby.sub_text), false));
            }
        }

        // Per-char style and link.
        let style_at = |i: usize| -> Style {
            if !md {
                return Style::default();
            }
            let run = para.char_shapes.iter().rev().find(|r| r.start_pos as usize <= i);
            let id = run.map(|r| r.char_shape_id).unwrap_or(para.char_shape_id);
            match self.doc.doc_info.char_shapes.get(id as usize) {
                Some(cs) => Style { bold: cs.bold, italic: cs.italic, strike: cs.strikeout },
                None => Style::default(),
            }
        };
        let link_at = |i: usize| -> Option<usize> {
            if !md {
                return None;
            }
            (0..para.hyperlinks.len()).find(|&k| {
                let s = para.hyperlinks[k].char_pos;
                i >= s && i < hyperlink_end(&para.hyperlinks, k, n)
            })
        };

        // Group into (link, style, text) segments.
        let mut segs: Vec<(Option<usize>, Style, String)> = Vec::new();
        let mut push = |link: Option<usize>, style: Style, s: &str| {
            if let Some(last) = segs.last_mut() {
                if last.0 == link && last.1 == style {
                    last.2.push_str(s);
                    return;
                }
            }
            segs.push((link, style, s.to_string()));
        };
        for i in 0..=n {
            let (link, style) = if i < n {
                (link_at(i), style_at(i))
            } else if n > 0 {
                (link_at(n - 1), style_at(n - 1))
            } else {
                (None, Style::default())
            };
            if let Some(list) = inserts.get(&i) {
                for (t, escaped) in list {
                    let t = if md && !escaped { escape_md(t) } else { t.clone() };
                    push(link, style, &t);
                }
            }
            if i == n {
                break;
            }
            let c = map_symbol_pua(chars[i]);
            let piece: String = match c {
                '\n' => {
                    if in_cell {
                        if md { "<br>".into() } else { " ".into() }
                    } else if md {
                        "\\\n".into()
                    } else {
                        "\n".into()
                    }
                }
                '\t' => if md || in_cell { " ".into() } else { "\t".into() },
                _ if md => escape_md_char(c),
                _ => c.to_string(),
            };
            push(link, style, &piece);
        }

        if !md {
            return segs.into_iter().map(|s| s.2).collect();
        }

        // Emit Markdown: group by link, then wrap style runs inside.
        let mut out = String::new();
        let mut i = 0;
        while i < segs.len() {
            let link = segs[i].0;
            let mut inner = String::new();
            while i < segs.len() && segs[i].0 == link {
                inner.push_str(&wrap_style(&segs[i].2, segs[i].1));
                i += 1;
            }
            match link {
                Some(k) if !inner.trim().is_empty() => {
                    let Some(url) = safe_url(&para.hyperlinks[k].url) else {
                        out.push_str(&inner);
                        continue;
                    };
                    let url = url.replace(' ', "%20").replace(')', "%29").replace('<', "%3C").replace('>', "%3E");
                    let (lead, core, trail) = split_ws(&inner);
                    out.push_str(lead);
                    out.push_str(&format!("[{}]({})", core, url));
                    out.push_str(trail);
                }
                _ => out.push_str(&inner),
            }
        }
        out
    }

    fn table(&mut self, t: &Table, in_cell: bool) -> String {
        let rows = t.row_count as usize;
        let cols = t.col_count as usize;
        if rows == 0 || cols == 0 {
            return String::new();
        }
        // Single-row and single-column tables are layout in practice: boxes
        // around a notice, or a banner holding a section title. Render their
        // cells as ordinary blocks so headings, bold and lists survive.
        if !in_cell && (rows == 1 || cols == 1) {
            let mut cells: Vec<&Cell> = t.cells.iter().collect();
            cells.sort_by_key(|c| (c.row, c.col));
            let mut blocks = Vec::new();
            for cell in cells {
                blocks.extend(self.items(&cell.content, false));
            }
            let sep = if self.md() { "\n\n" } else { "\n" };
            return blocks.into_iter().filter(|b| !b.trim().is_empty()).collect::<Vec<_>>().join(sep);
        }

        self.table_depth += 1;
        let mut grid: Vec<Vec<String>> = vec![vec![String::new(); cols]; rows];
        for cell in &t.cells {
            let (r, c) = (cell.row as usize, cell.col as usize);
            if r >= rows || c >= cols {
                continue;
            }
            let parts: Vec<String> = self
                .items(&cell.content, true)
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            grid[r][c] = if self.md() {
                // A nested table starts and ends its own line.
                parts.join("<br>").replace("<br><table>", "<table>").replace("</table><br>", "</table>")
            } else {
                parts.join(" ")
            };
        }
        self.table_depth -= 1;

        // Drop columns and rows that are empty everywhere (arrow columns in
        // flow charts, spacer rows).
        let keep_cols: Vec<usize> = (0..cols).filter(|&c| grid.iter().any(|row| !row[c].is_empty())).collect();
        let grid: Vec<Vec<String>> = grid
            .into_iter()
            .map(|row| keep_cols.iter().map(|&c| row[c].clone()).collect::<Vec<_>>())
            .filter(|row| row.iter().any(|c| !c.is_empty()))
            .collect();
        let cols = keep_cols.len();
        if grid.is_empty() || cols == 0 {
            return String::new();
        }

        // Markdown has no syntax for a table inside a table cell, but allows
        // inline HTML there, which keeps the rows and columns.
        if in_cell && self.md() && grid.len() > 1 && cols > 1 {
            let row_html = |row: &Vec<String>| {
                format!("<tr>{}</tr>", row.iter().map(|c| format!("<td>{}</td>", c)).collect::<String>())
            };
            return format!("<table>{}</table>", grid.iter().map(row_html).collect::<String>());
        }

        if in_cell {
            let cell_sep = if self.md() { " / " } else { " | " };
            let row_sep = if self.md() { "<br>" } else { "; " };
            return grid
                .iter()
                .map(|row| row.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(cell_sep))
                .filter(|r| !r.is_empty())
                .collect::<Vec<_>>()
                .join(row_sep);
        }

        if !self.md() {
            return grid
                .iter()
                .map(|row| row.join("\t").trim_end().to_string())
                .filter(|r| !r.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
        }

        let line = |row: &Vec<String>| format!("| {} |", row.iter().map(|c| c.trim()).collect::<Vec<_>>().join(" | "));
        let mut out = vec![line(&grid[0]), format!("|{}", " --- |".repeat(cols))];
        for row in &grid[1..] {
            out.push(line(row));
        }
        out.join("\n")
    }
}

/// Symbol fonts (mostly Wingdings) store glyphs in the private use area
/// U+F020-U+F0FF. In HTML the font draws them; in text they are invisible
/// noise, so map the common ones to standard Unicode.
pub(crate) fn map_symbol_pua(c: char) -> char {
    match c as u32 {
        0xF09E => '·',
        0xF09F => '•',
        0xF06C => '●',
        0xF06E => '■',
        0xF071 => '❑',
        0xF0A7 => '▪',
        0xF0A8 => '◻',
        0xF0D8 => '➢',
        0xF0E0 => '→',
        0xF0E8 => '➔',
        0xF0EF => '⇦',
        0xF0F0 => '⇨',
        0xF0F1 => '⇧',
        0xF0F2 => '⇩',
        0xF0FB => '✗',
        0xF0FC => '✓',
        0xF0FD => '☒',
        0xF0FE => '☑',
        _ => c,
    }
}

fn wrap_style(text: &str, style: Style) -> String {
    let (open, close) = match (style.bold, style.italic) {
        (true, true) => ("***", "***"),
        (true, false) => ("**", "**"),
        (false, true) => ("*", "*"),
        (false, false) => ("", ""),
    };
    let (sopen, sclose) = if style.strike { ("~~", "~~") } else { ("", "") };
    if open.is_empty() && sopen.is_empty() {
        return text.to_string();
    }
    let (lead, core, trail) = split_ws(text);
    let (punct_lead, core, punct_trail) = split_punct(core);
    if core.is_empty() {
        return text.to_string();
    }
    format!("{}{}{}{}{}{}{}{}{}", lead, punct_lead, sopen, open, core, close, sclose, punct_trail, trail)
}

/// Move punctuation at either end of `s` outside of emphasis markers.
/// CommonMark won't open `**` right before punctuation that follows a
/// letter, or close it right after punctuation that is followed by a letter,
/// which happens constantly in Korean (`'**제목'**을`). Backslash escapes
/// are kept together with the character they escape.
fn split_punct(s: &str) -> (&str, &str, &str) {
    let is_word = |c: char| c.is_alphanumeric();
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut start = 0; // index into chars
    while start < chars.len() && !is_word(chars[start].1) {
        start += if chars[start].1 == '\\' { 2 } else { 1 };
    }
    let mut end = chars.len();
    while end > start && !is_word(chars[end - 1].1) {
        let escaped = end >= 2 && chars[end - 2].1 == '\\' && end - 2 >= start;
        end -= if escaped { 2 } else { 1 };
    }
    let start = start.min(chars.len());
    let b_start = chars.get(start).map(|c| c.0).unwrap_or(s.len());
    let b_end = if end > start { chars.get(end).map(|c| c.0).unwrap_or(s.len()) } else { b_start };
    (&s[..b_start], &s[b_start..b_end], &s[b_end..])
}

/// Split leading and trailing whitespace off a string. Markdown emphasis
/// markers must touch the text they wrap.
fn split_ws(s: &str) -> (&str, &str, &str) {
    let core_start = s.len() - s.trim_start().len();
    let core_end = s.trim_end().len().max(core_start);
    (&s[..core_start], &s[core_start..core_end], &s[core_end..])
}

/// An equation script as inline code. A blank line would end the code span and
/// let the rest through as raw HTML, so line breaks become spaces.
fn md_code(s: &str) -> String {
    format!("`{}`", s.replace('`', "'").replace(['\n', '\r'], " "))
}

fn escape_md_char(c: char) -> String {
    match c {
        '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '|' | '~' => format!("\\{}", c),
        _ => c.to_string(),
    }
}

fn escape_md(s: &str) -> String {
    s.chars().map(escape_md_char).collect()
}

/// Stop each line of a plain paragraph from turning into a heading, code
/// block or numbered list. Numbered lists would be renumbered by Markdown
/// renderers, losing the document's own numbers, so their markers are
/// escaped. Bullet-style "- " lines are left alone: rendering them as a list
/// loses nothing.
fn protect_line_start(text: &str) -> String {
    text.split('\n').map(protect_one_line).collect::<Vec<_>>().join("\n")
}

fn protect_one_line(line: &str) -> String {
    let trimmed = line.trim_start_matches(' ');
    let indent = line.len() - trimmed.len();
    let mut out = String::new();
    // Four spaces would make an indented code block.
    out.push_str(if indent >= 4 { "   " } else { &line[..indent] });
    if trimmed.starts_with('#') || trimmed.starts_with('+') || trimmed.starts_with('=') {
        out.push('\\');
        out.push_str(trimmed);
        return out;
    }
    let digits = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits) {
        let rest = &trimmed[digits..];
        if (rest.starts_with('.') || rest.starts_with(')'))
            && rest[1..].chars().next().map_or(true, |c| c == ' ' || c == '\t')
        {
            out.push_str(&trimmed[..digits]);
            out.push('\\');
            out.push_str(rest);
            return out;
        }
    }
    out.push_str(trimmed);
    out
}

/// Rebuild the line breaks of a multi-line Markdown paragraph. A hard break
/// (`\\` + newline) only works between two lines of the same paragraph;
/// before a blank line, before a list item or at the end it shows up as a
/// literal backslash. So: strip every break marker, drop empty lines, and
/// re-add a break only where the next line continues the paragraph.
/// An even number of trailing backslashes is an escaped backslash and stays.
fn drop_dangling_break(s: &str) -> String {
    let lines: Vec<String> = s
        .split('\n')
        .map(|line| {
            let mut l = line.trim_end().to_string();
            if l.chars().rev().take_while(|&c| c == '\\').count() % 2 == 1 {
                l.pop();
            }
            l.trim_end().to_string()
        })
        .filter(|l| !l.trim().is_empty())
        .collect();
    let starts_block = |l: &str| {
        let t = l.trim_start();
        t.starts_with("- ") || t.starts_with("* ") || t.starts_with("> ") || t == "-"
    };
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        if let Some(next) = lines.get(i + 1) {
            out.push_str(if starts_block(next) { "\n" } else { "\\\n" });
        }
    }
    out
}

fn collapse_blank_lines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank_run = 0;
    for line in s.split('\n') {
        let blank = line.trim().is_empty();
        if blank {
            blank_run += 1;
            if blank_run > 1 {
                continue;
            }
            out.push('\n');
        } else {
            blank_run = 0;
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    out.trim_matches('\n').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emphasis_keeps_punctuation_outside_for_korean() {
        let s = Style { bold: true, ..Default::default() };
        assert_eq!(wrap_style("‘지침’", s), "‘**지침**’");
        assert_eq!(wrap_style(" 제목 ", s), " **제목** ");
        assert_eq!(wrap_style("\\*\\*", s), "\\*\\*");
    }

    #[test]
    fn line_starts_are_protected() {
        assert_eq!(protect_line_start("1. 사업 개요"), "1\\. 사업 개요");
        assert_eq!(protect_line_start("2026. 2. 26."), "2026\\. 2. 26.");
        assert_eq!(protect_line_start("# 표"), "\\# 표");
        assert_eq!(protect_line_start("- 항목"), "- 항목");
        assert_eq!(protect_line_start("      들여쓰기"), "   들여쓰기");
    }

    #[test]
    fn dangling_breaks_are_removed() {
        assert_eq!(drop_dangling_break("가\\\n\\\n나\\"), "가\\\n나");
        assert_eq!(drop_dangling_break("가\\\n- 나"), "가\n- 나");
        assert_eq!(drop_dangling_break("경로 \\\\"), "경로 \\\\");
    }

    #[test]
    fn equations_stay_inside_the_code_span() {
        assert_eq!(md_code("a over b"), "`a over b`");
        assert_eq!(md_code("a`\n\n<b>"), "`a'  <b>`");
    }

    #[test]
    fn markdown_escapes_special_characters() {
        assert_eq!(escape_md("a*b_c[d]|e<f>~"), "a\\*b\\_c\\[d\\]\\|e\\<f\\>\\~");
    }
}
