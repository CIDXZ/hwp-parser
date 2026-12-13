// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Document model types for HWP 5.0

#[derive(Debug, Clone)]
pub struct HwpDocument {
    pub doc_info: DocInfo,
    pub sections: Vec<Section>,
    pub images: Vec<ImageData>, // resolved image data, indexed by bin_data_id - 1
}

#[derive(Debug, Clone)]
pub struct ImageData {
    /// Decoded bytes. Empty if the picture is missing, or if it was not
    /// decoded (`ParseOptions { images: false }`); `mime_type` is set in the
    /// second case.
    pub data: Vec<u8>,
    pub mime_type: String,
}

#[derive(Debug, Clone)]
pub struct DocInfo {
    pub section_count: u16,
    pub face_names: Vec<FaceName>,
    pub face_name_offsets: [usize; 7], // cumulative offsets into face_names per language group
    pub char_shapes: Vec<CharShape>,
    pub para_shapes: Vec<ParaShape>,
    pub border_fills: Vec<BorderFill>,
    pub bin_data: Vec<BinDataItem>,
    pub numberings: Vec<Numbering>,
    pub bullets: Vec<Bullet>,
    pub tab_defs: Vec<TabDef>,
    pub styles: Vec<Style>,
}

#[derive(Debug, Clone)]
pub struct Style {
    pub name: String,           // local (Korean) style name
    pub en_name: String,        // English style name
    pub style_type: u8,         // 0=paragraph, 1=character (Table 43)
    pub next_style_id: u8,      // next style reference
    pub para_shape_id: u16,     // ParaShape reference
    pub char_shape_id: u16,     // CharShape reference
}

#[derive(Debug, Clone)]
pub struct TabDef {
    pub auto_left: bool,
    pub auto_right: bool,
    pub tabs: Vec<TabItem>,
}

#[derive(Debug, Clone)]
pub struct TabItem {
    pub position: u32,  // HWPUNIT
    pub tab_type: u8,   // 0=left, 1=right, 2=center, 3=decimal
    pub fill_type: u8,  // 0=none, 1=dot, 2=dash, 3=underscore etc
}

#[derive(Debug, Clone)]
pub struct BinDataItem {
    pub bin_type: BinDataType,
    pub storage_id: u16,
    pub extension: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinDataType {
    Link,
    Embedding,
    Storage,
}

#[derive(Debug, Clone)]
pub struct FaceName {
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct CharShape {
    pub face_name_ids: [u16; 7], // per-language font IDs
    pub font_sizes: [i32; 7],    // in HWPUNIT (1/100 pt)
    pub width_ratios: [u8; 7],   // per-language 장평 50-200% (Table 33, offset 14)
    pub letter_spacing: i8,      // -50% ~ 50% of font size (Table 33, offset 21)
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikeout: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub emphasis: bool,
    pub text_color: u32,         // COLORREF 0x00BBGGRR
    pub underline_color: u32,    // COLORREF (offset 56)
    pub strikeout_color: u32,    // COLORREF (offset 70, 5.0.3.0+)
}

#[derive(Debug, Clone)]
pub struct ParaShape {
    pub alignment: Alignment,
    pub left_margin: i32,   // HWPUNIT
    pub right_margin: i32,  // HWPUNIT
    pub indent: i32,        // HWPUNIT
    pub spacing_top: i32,   // HWPUNIT — paragraph spacing above
    pub spacing_bottom: i32,// HWPUNIT — paragraph spacing below
    pub line_spacing_type: u8,
    pub line_spacing: i32,
    pub head_type: u8,    // 0=none, 1=outline, 2=numbering, 3=bullet
    pub head_level: u8,   // 0-based level (0=level1, 6=level7)
    pub numbering_id: u16, // 1-based reference to Numbering or Bullet (vec index is id - 1)
    pub tab_def_id: u16,  // reference to TabDef (0-based)
    pub border_fill_id: u16, // reference to BorderFill (1-based)
    pub border_spacing: [i16; 4], // left, right, top, bottom in HWPUNIT
}

#[derive(Debug, Clone, Copy)]
pub enum Alignment {
    Justify,
    Left,
    Right,
    Center,
    Distribute,
    DistributeSpace,
}

#[derive(Debug, Clone)]
pub struct BorderFill {
    pub border_types: [u8; 4],  // per-side structs: index order from binary data
    pub border_widths: [u8; 4], // per-side: 0=left, 1=right, 2=top, 3=bottom
    pub border_colors: [u32; 4],
    pub fill: FillInfo,
}

#[derive(Debug, Clone, Default)]
pub struct FillInfo {
    pub solid_color: Option<u32>,   // COLORREF for solid fill (type & 0x01)
    pub gradient: Option<GradientFill>, // gradient fill (type & 0x04)
    pub image_fill: Option<ImageFill>,  // image fill (type & 0x02)
}

#[derive(Debug, Clone)]
pub struct GradientFill {
    pub gradient_type: u8,   // 1=linear, 2=radial, 3=conical, 4=square
    pub angle: i16,          // start angle in degrees
    pub center_x: i16,      // 0-100
    pub center_y: i16,      // 0-100
    pub blur: i16,           // 0-100
    pub colors: Vec<u32>,   // COLORREFs
    pub positions: Vec<i32>, // color stop positions (only if > 2 colors)
}

#[derive(Debug, Clone)]
pub struct ImageFill {
    pub fill_type: u8,       // Table 31: 0=tile, 5=stretch, 6=center, etc.
    pub bin_item_id: u16,    // BinData reference
    pub brightness: i8,
    pub contrast: i8,
    pub effect: u8,          // 0=real, 1=grayscale, 2=b&w
}

#[derive(Debug, Clone)]
pub struct NumberingLevel {
    pub format_type: u8,     // Table 41: 0=arabic, 2=I,II,III, 4=A,B,C, 8=가,나,다, etc.
    pub format_string: String, // e.g. "^1.", "^2)", "(^5)"
}

#[derive(Debug, Clone)]
pub struct Numbering {
    pub levels: Vec<NumberingLevel>, // up to 7 (or 10) levels
    pub start_number: u16,
    pub start_numbers: Vec<u32>, // per-level start numbers (5.0.2.5+)
}

#[derive(Debug, Clone)]
pub struct Bullet {
    pub bullet_char: char,
}

#[derive(Debug, Clone)]
pub struct PageDef {
    pub width: u32,        // HWPUNIT
    pub height: u32,       // HWPUNIT
    pub left_margin: u32,  // HWPUNIT
    pub right_margin: u32, // HWPUNIT
    pub top_margin: u32,   // HWPUNIT
    pub bottom_margin: u32,// HWPUNIT
    pub header_margin: u32,// HWPUNIT
    pub footer_margin: u32,// HWPUNIT
    pub gutter: u32,       // HWPUNIT
    pub landscape: bool,
    pub page_border_fill_id: u16, // BorderFill ID for page background (Table 134)
}

impl Default for PageDef {
    fn default() -> Self {
        // A4 with standard HWP margins (all in HWPUNIT = 1/7200 inch)
        PageDef {
            width: 59528,      // 210mm
            height: 84188,     // 297mm
            left_margin: 8504, // ~30mm
            right_margin: 8504,
            top_margin: 5668,  // ~20mm
            bottom_margin: 4252, // ~15mm
            header_margin: 4252,
            footer_margin: 4252,
            gutter: 0,
            landscape: false,
            page_border_fill_id: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Section {
    pub page_def: PageDef,
    pub content: Vec<ContentItem>,
    pub headers: Vec<HeaderFooter>,
    pub footers: Vec<HeaderFooter>,
    pub footnotes: Vec<Footnote>,
    pub endnotes: Vec<Footnote>,
    pub column_count: u16,
}

#[derive(Debug, Clone)]
pub struct HeaderFooter {
    pub page_kind: u8, // 0=both, 1=even, 2=odd (Table 141)
    pub content: Vec<ContentItem>,
}

#[derive(Debug, Clone)]
pub struct Footnote {
    pub content: Vec<ContentItem>,
}

#[derive(Debug, Clone)]
pub enum ContentItem {
    Paragraph(Paragraph),
    Table(Table),
    Picture(Picture),
    TextBox(TextBox),
    Equation(Equation),
    Drawing(Drawing),
}

/// Position info for GSO objects from CTRL_HEADER (Table 69/70)
#[derive(Debug, Clone, Copy, Default)]
pub struct GsoPosition {
    pub vert_offset: i32,   // HWPUNIT, signed — relative to vert_ref
    pub horiz_offset: i32,  // HWPUNIT, signed — relative to horiz_ref
    pub vert_ref: u8,       // 0=paper, 1=page, 2=para
    pub horiz_ref: u8,      // 0=page, 1=page, 2=column, 3=para
    pub as_char: bool,      // bit 0: treat as inline character
    pub z_order: i32,       // stacking order (higher = on top)
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub bin_data_id: u16, // 1-based reference into DocInfo.bin_data
    pub width: u32,       // HWPUNIT from CTRL_HEADER
    pub height: u32,      // HWPUNIT from CTRL_HEADER
    pub position: GsoPosition,
}

#[derive(Debug, Clone)]
pub struct TextBox {
    pub width: u32,       // HWPUNIT from CTRL_HEADER
    pub height: u32,      // HWPUNIT from CTRL_HEADER
    pub content: Vec<ContentItem>,
    pub position: GsoPosition,
}

#[derive(Debug, Clone)]
pub struct Equation {
    pub script: String,   // EQN equation script
    pub width: u32,       // HWPUNIT
    pub height: u32,      // HWPUNIT
    pub font_size: u32,   // HWPUNIT (1/7200 inch)
    pub color: u32,       // COLORREF
    pub position: GsoPosition,
}

#[derive(Debug, Clone)]
pub struct Drawing {
    pub shape_type: DrawingType,
    pub width: u32,       // HWPUNIT
    pub height: u32,      // HWPUNIT
    pub position: GsoPosition,
}

#[derive(Debug, Clone, Copy)]
pub enum DrawingType {
    Line,
    Rectangle,
    Ellipse,
    Arc,
    Polygon,
    Curve,
}

#[derive(Debug, Clone)]
pub struct Paragraph {
    pub text: String,
    pub char_shape_id: u32,
    pub para_shape_id: u16,
    pub char_shapes: Vec<TextRun>, // char shape changes within the paragraph
    pub hyperlinks: Vec<Hyperlink>, // hyperlinks in this paragraph, in text order
    pub notes: Vec<NoteRef>,        // footnote / endnote references, in text order
    pub auto_numbers: Vec<AutoNumber>, // inline auto-numbering substitutions
    pub rubies: Vec<RubyText>,     // ruby annotations (덧말) in text order
    pub floating: Vec<ContentItem>, // floating GSOs anchored to this paragraph (as_char=false)
}

#[derive(Debug, Clone)]
pub struct Hyperlink {
    pub char_pos: usize,         // character position in decoded text where link starts
    pub end_pos: Option<usize>,  // where the link field ends, if the end marker was found
    pub url: String,
}

/// Position of a footnote or endnote reference inside a paragraph.
#[derive(Debug, Clone)]
pub struct NoteRef {
    pub char_pos: usize, // character position in decoded text
    pub number: usize,   // 1-based index into Section.footnotes or Section.endnotes
    pub endnote: bool,
}

#[derive(Debug, Clone)]
pub struct AutoNumber {
    pub char_pos: usize, // character position in decoded text
    pub text: String,     // rendered number text (e.g., "1", "2")
}

#[derive(Debug, Clone)]
pub struct RubyText {
    pub char_pos: usize,    // character position in decoded text
    pub main_text: String,  // base text (may be empty if inline)
    pub sub_text: String,   // annotation text
    pub position: u8,       // 0=above, 1=below, 2=center
    pub alignment: u8,      // 0=justify, 1=left, 2=right, 3=center, 4=distribute
}

#[derive(Debug, Clone)]
pub struct TextRun {
    pub start_pos: u32,
    pub char_shape_id: u32,
}

#[derive(Debug, Clone)]
pub struct Table {
    pub row_count: u16,
    pub col_count: u16,
    pub cell_spacing: u16,
    pub cells: Vec<Cell>,
    pub border_fill_id: u16,
    pub default_margins: [u16; 4], // left, right, top, bottom from TABLE record (Table 77)
    pub row_heights: Vec<u16>,     // cells per row (Table 75 "Row Size", offset 18); not a height
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub col: u16,
    pub row: u16,
    pub col_span: u16,
    pub row_span: u16,
    pub width: u32,  // HWPUNIT
    pub height: u32, // HWPUNIT
    pub margins: [u16; 4], // left, right, top, bottom in HWPUNIT16
    pub border_fill_id: u16,
    pub vert_align: u8,   // 0=top, 1=center, 2=bottom (from LIST_HEADER bits 5-6)
    pub content: Vec<ContentItem>,
}
