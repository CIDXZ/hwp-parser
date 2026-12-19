// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! HWPX (OWPML, KS X 6101) reader.
//!
//! An .hwpx file is a ZIP package of XML parts. This module maps it onto the
//! same document model the HWP 5.0 reader produces, so every renderer works
//! on both formats unchanged. Where HWPX stores a value two ways (the
//! `hp:switch` blocks), the `hp:default` branch is used because it carries
//! the same units as the binary format.

use crate::caption::{place_floating, place_inline, Caption, Side};
use crate::model::*;
use crate::xml::{self, Element, Node};
use crate::zip::ZipArchive;

/// Manifest id of each binary item, in order; index + 1 is the HWP-style
/// 1-based bin data id. Documents have few items, so a linear scan is fine.
struct BinIds(Vec<String>);

impl BinIds {
    fn get(&self, id: &str) -> Option<u16> {
        self.0.iter().position(|x| x == id).map(|i| i as u16 + 1)
    }
}

/// True if the bytes look like a ZIP package (HWPX) rather than OLE (HWP).
pub fn is_zip(data: &[u8]) -> bool {
    data.len() >= 4 && data[0..4] == [0x50, 0x4B, 0x03, 0x04]
}

pub fn parse_hwpx(data: &[u8], load_images: bool) -> Result<HwpDocument, String> {
    let zip = ZipArchive::open(data)?;

    if let Ok(m) = zip.read_string("META-INF/manifest.xml") {
        if m.contains("encryption-data") {
            return Err("Encrypted documents are not supported".into());
        }
    }

    let pkg = Package::read(&zip)?;

    // Binary items (pictures) in manifest order; ids are 1-based like HWP.
    let mut bin_ids = BinIds(Vec::new());
    let mut bin_data = Vec::new();
    let mut images = Vec::new();
    for (id, href) in &pkg.bin_items {
        let ext = href.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        let (bytes, mime) = if !load_images {
            let mime = if zip.contains(href) { crate::detect_mime(&[], &ext) } else { String::new() };
            (Vec::new(), mime)
        } else {
            let bytes = zip.read(href).unwrap_or_default();
            let mime = if bytes.is_empty() { String::new() } else { crate::detect_mime(&bytes, &ext) };
            (bytes, mime)
        };
        bin_data.push(BinDataItem { bin_type: BinDataType::Embedding, storage_id: bin_data.len() as u16 + 1, extension: ext });
        images.push(ImageData { data: bytes, mime_type: mime });
        bin_ids.0.push(id.clone());
    }

    let header_src = zip.read_string(&pkg.header)?;
    let header = xml::parse(&header_src).map_err(|e| format!("header.xml: {}", e))?;
    let mut doc_info = parse_header(&header, &bin_ids);
    doc_info.bin_data = bin_data;

    let mut sections = Vec::new();
    for path in &pkg.sections {
        let src = zip.read_string(path)?;
        // Line segment arrays are Hancom's cached line layout: about half the
        // elements of a section and no content, so they are never built.
        let root = xml::parse_skipping(&src, &["linesegarray"]).map_err(|e| format!("{}: {}", path, e))?;
        sections.push(SectionReader::new(&bin_ids).read(&root));
    }
    doc_info.section_count = sections.len() as u16;

    Ok(HwpDocument { doc_info, sections, images })
}

// ---------------------------------------------------------------------------
// Package manifest
// ---------------------------------------------------------------------------

struct Package {
    header: String,
    sections: Vec<String>,
    bin_items: Vec<(String, String)>, // (manifest id, path)
}

impl Package {
    fn read(zip: &ZipArchive) -> Result<Self, String> {
        let hpf_path = zip
            .read_string("META-INF/container.xml")
            .ok()
            .and_then(|s| {
                let c = xml::parse(&s).ok()?;
                c.find("rootfile").and_then(|r| r.attr_text("full-path").map(|p| p.into_owned()))
            })
            .filter(|p| zip.contains(p))
            .unwrap_or_else(|| "Contents/content.hpf".to_string());

        let mut items: Vec<(String, String, String)> = Vec::new(); // id, href, media type
        let mut spine: Vec<String> = Vec::new();
        let opf_src = zip.read_string(&hpf_path).unwrap_or_default();
        if let Ok(opf) = xml::parse(&opf_src) {
            if let Some(manifest) = opf.find("manifest") {
                for it in manifest.children_named("item") {
                    items.push((
                        it.attr_text("id").unwrap_or_default().into_owned(),
                        it.attr_text("href").unwrap_or_default().into_owned(),
                        it.attr("media-type").unwrap_or("").to_string(),
                    ));
                }
            }
            if let Some(s) = opf.find("spine") {
                spine = s.children_named("itemref").filter_map(|r| r.attr("idref").map(str::to_string)).collect();
            }
        }
        let href_of = |id: &str| items.iter().find(|(i, _, _)| i == id).map(|(_, h, _)| h.clone());

        let header = href_of("header")
            .filter(|h| zip.contains(h))
            .unwrap_or_else(|| "Contents/header.xml".to_string());

        let mut sections: Vec<String> = spine
            .iter()
            .filter_map(|id| href_of(id))
            .filter(|h| is_section_path(h) && zip.contains(h))
            .collect();
        if sections.is_empty() {
            let mut found: Vec<(u32, String)> = zip
                .names()
                .filter(|n| is_section_path(n))
                .map(|n| (section_number(n), n.to_string()))
                .collect();
            found.sort_unstable();
            sections = found.into_iter().map(|(_, n)| n).collect();
        }
        if sections.is_empty() {
            return Err("HWPX: no section parts found".into());
        }

        let bin_items = items
            .iter()
            .filter(|(_, h, _)| h.starts_with("BinData/"))
            .map(|(i, h, _)| (i.clone(), h.clone()))
            .collect();

        Ok(Package { header, sections, bin_items })
    }
}

fn is_section_path(p: &str) -> bool {
    let name = p.rsplit('/').next().unwrap_or(p);
    name.starts_with("section") && name.ends_with(".xml")
}

fn section_number(p: &str) -> u32 {
    let name = p.rsplit('/').next().unwrap_or(p);
    name.trim_start_matches("section").trim_end_matches(".xml").parse().unwrap_or(u32::MAX)
}

// ---------------------------------------------------------------------------
// Value helpers
// ---------------------------------------------------------------------------

/// "#RRGGBB" (or "#AARRGGBB") to COLORREF 0x00BBGGRR. "none" gives None.
fn parse_color(s: &str) -> Option<u32> {
    let h = s.trim().strip_prefix('#')?;
    let h = if h.len() > 6 { &h[h.len() - 6..] } else { h };
    let v = u32::from_str_radix(h, 16).ok()?;
    let (r, g, b) = ((v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF);
    Some((b << 16) | (g << 8) | r)
}

fn color_attr(e: &Element, name: &str) -> u32 {
    e.attr(name).and_then(parse_color).unwrap_or(0)
}

fn int(e: &Element, name: &str) -> i32 {
    e.attr_i32(name).unwrap_or(0)
}

fn uint(e: &Element, name: &str) -> u32 {
    e.attr_i64(name).unwrap_or(0).max(0) as u32
}

fn flag(e: &Element, name: &str) -> bool {
    matches!(e.attr(name), Some("1") | Some("true"))
}

/// Children with `hp:switch` blocks resolved to their `hp:default` branch
/// (or the first `hp:case` when there is no default).
fn resolved_children<'e, 'a>(e: &'e Element<'a>) -> Vec<&'e Element<'a>> {
    let mut out = Vec::new();
    for c in e.elements() {
        if c.name == "switch" {
            let branch = c.child("default").or_else(|| c.child("case"));
            if let Some(b) = branch {
                out.extend(resolved_children(b));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Place items by their numeric id into a dense vec. Gaps get `fill()`.
fn by_id<T>(items: Vec<(usize, T)>, base: usize, fill: impl Fn() -> T) -> Vec<T> {
    let len = items.iter().map(|(id, _)| id.saturating_sub(base) + 1).max().unwrap_or(0).min(65536);
    let mut slots: Vec<Option<T>> = (0..len).map(|_| None).collect();
    for (id, item) in items {
        if let Some(s) = slots.get_mut(id.saturating_sub(base)) {
            *s = Some(item);
        }
    }
    slots.into_iter().map(|s| s.unwrap_or_else(&fill)).collect()
}

fn id_of(e: &Element) -> usize {
    e.attr_i64("id").unwrap_or(0).clamp(0, 65535) as usize
}

const LANGS: [&str; 7] = ["hangul", "latin", "hanja", "japanese", "other", "symbol", "user"];
const FONTFACE_LANGS: [&str; 7] = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];

fn num_format(s: &str) -> u8 {
    match s {
        "DIGIT" => 0,
        "CIRCLED_DIGIT" => 1,
        "ROMAN_CAPITAL" => 2,
        "ROMAN_SMALL" => 3,
        "LATIN_CAPITAL" => 4,
        "LATIN_SMALL" => 5,
        "CIRCLED_LATIN_CAPITAL" => 6,
        "CIRCLED_LATIN_SMALL" => 7,
        "HANGUL_SYLLABLE" => 8,
        "CIRCLED_HANGUL_SYLLABLE" => 9,
        "HANGUL_JAMO" => 10,
        "CIRCLED_HANGUL_JAMO" => 11,
        "HANGUL_PHONETIC" => 12,
        "IDEOGRAPH" => 13,
        "CIRCLED_IDEOGRAPH" => 14,
        _ => 0,
    }
}

fn line_type(s: &str) -> u8 {
    match s {
        "NONE" => 0,
        "SOLID" => 1,
        "DASH" => 2,
        "DOT" => 3,
        "DASH_DOT" => 4,
        "DASH_DOT_DOT" => 5,
        "LONG_DASH" => 6,
        "CIRCLE" => 7,
        "DOUBLE_SLIM" => 8,
        "SLIM_THICK" => 9,
        "THICK_SLIM" => 10,
        "SLIM_THICK_SLIM" => 11,
        "WAVE" => 12,
        "DOUBLE_WAVE" => 13,
        "THICK_3D" => 14,
        "THICK_3D_REVERS" => 15,
        "3D" => 16,
        "3D_REVERS" => 17,
        _ => 1,
    }
}

/// "0.12 mm" to the HWP border width code (Table 26).
fn line_width(s: &str) -> u8 {
    // Widths in hundredths of a millimetre, indexed by code.
    const W: [i32; 16] = [10, 12, 15, 20, 25, 30, 40, 50, 60, 70, 100, 150, 200, 300, 400, 500];
    let v = s.trim().trim_end_matches("mm").trim();
    let (whole, frac) = v.split_once('.').unwrap_or((v, ""));
    let mut hundredths = whole.parse::<i32>().unwrap_or(0) * 100;
    for (i, d) in frac.bytes().take(2).enumerate() {
        if d.is_ascii_digit() {
            hundredths += (d - b'0') as i32 * if i == 0 { 10 } else { 1 };
        }
    }
    let mut best = 0;
    for (i, w) in W.iter().enumerate() {
        if (w - hundredths).abs() < (W[best] - hundredths).abs() {
            best = i;
        }
    }
    best as u8
}

fn image_fill_mode(s: &str) -> u8 {
    const MODES: [&str; 16] = [
        "TILE", "TILE_HORZ_TOP", "TILE_HORZ_BOTTOM", "TILE_VERT_LEFT", "TILE_VERT_RIGHT", "TOTAL", "CENTER",
        "CENTER_TOP", "CENTER_BOTTOM", "LEFT_CENTER", "LEFT_TOP", "LEFT_BOTTOM", "RIGHT_CENTER", "RIGHT_TOP",
        "RIGHT_BOTTOM", "ZOOM",
    ];
    MODES.iter().position(|m| *m == s).unwrap_or(0) as u8
}

// ---------------------------------------------------------------------------
// header.xml -> DocInfo
// ---------------------------------------------------------------------------

fn default_char_shape() -> CharShape {
    CharShape {
        face_name_ids: [0; 7],
        font_sizes: [1000; 7],
        width_ratios: [100; 7],
        letter_spacing: 0,
        bold: false,
        italic: false,
        underline: false,
        strikeout: false,
        superscript: false,
        subscript: false,
        emphasis: false,
        text_color: 0,
        underline_color: 0,
        strikeout_color: 0,
    }
}

fn default_para_shape() -> ParaShape {
    ParaShape {
        alignment: Alignment::Justify,
        left_margin: 0,
        right_margin: 0,
        indent: 0,
        spacing_top: 0,
        spacing_bottom: 0,
        line_spacing_type: 0,
        line_spacing: 160,
        head_type: 0,
        head_level: 0,
        numbering_id: 0,
        tab_def_id: 0,
        border_fill_id: 0,
        border_spacing: [0; 4],
    }
}

fn empty_border_fill() -> BorderFill {
    BorderFill { border_types: [0; 4], border_widths: [0; 4], border_colors: [0; 4], fill: FillInfo::default() }
}

fn parse_header(head: &Element, bin_ids: &BinIds) -> DocInfo {
    let mut info = DocInfo {
        section_count: 0,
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
    let ref_list = match head.find("refList") {
        Some(r) => r,
        None => return info,
    };

    if let Some(faces) = ref_list.child("fontfaces") {
        for (g, lang) in FONTFACE_LANGS.iter().enumerate() {
            info.face_name_offsets[g] = info.face_names.len();
            if let Some(ff) = faces.children_named("fontface").find(|f| f.attr("lang") == Some(lang)) {
                let fonts: Vec<(usize, FaceName)> = ff
                    .children_named("font")
                    .map(|f| (id_of(f), FaceName { name: f.attr_text("face").unwrap_or_default().into_owned() }))
                    .collect();
                info.face_names.extend(by_id(fonts, 0, || FaceName { name: String::new() }));
            }
        }
    }

    if let Some(bfs) = ref_list.child("borderFills") {
        let items = bfs.children_named("borderFill").map(|b| (id_of(b), parse_border_fill(b, bin_ids))).collect();
        info.border_fills = by_id(items, 1, empty_border_fill);
    }

    if let Some(cps) = ref_list.child("charProperties") {
        let items = cps.children_named("charPr").map(|c| (id_of(c), parse_char_pr(c))).collect();
        info.char_shapes = by_id(items, 0, default_char_shape);
    }

    if let Some(tps) = ref_list.child("tabProperties") {
        let items = tps.children_named("tabPr").map(|t| (id_of(t), parse_tab_pr(t))).collect();
        info.tab_defs = by_id(items, 0, || TabDef { auto_left: false, auto_right: false, tabs: Vec::new() });
    }

    if let Some(nums) = ref_list.child("numberings") {
        let items = nums.children_named("numbering").map(|n| (id_of(n), parse_numbering(n))).collect();
        info.numberings = by_id(items, 1, || Numbering { levels: Vec::new(), start_number: 1, start_numbers: Vec::new() });
    }

    if let Some(bs) = ref_list.child("bullets") {
        let items = bs
            .children_named("bullet")
            .map(|b| (id_of(b), Bullet { bullet_char: b.attr_text("char").and_then(|c| c.chars().next()).unwrap_or('-') }))
            .collect();
        info.bullets = by_id(items, 1, || Bullet { bullet_char: '-' });
    }

    if let Some(pps) = ref_list.child("paraProperties") {
        let items = pps.children_named("paraPr").map(|p| (id_of(p), parse_para_pr(p))).collect();
        info.para_shapes = by_id(items, 0, default_para_shape);
    }

    if let Some(ss) = ref_list.child("styles") {
        let items = ss
            .children_named("style")
            .map(|s| {
                (
                    id_of(s),
                    Style {
                        name: s.attr_text("name").unwrap_or_default().into_owned(),
                        en_name: s.attr_text("engName").unwrap_or_default().into_owned(),
                        style_type: if s.attr("type") == Some("CHAR") { 1 } else { 0 },
                        next_style_id: uint(s, "nextStyleIDRef") as u8,
                        para_shape_id: uint(s, "paraPrIDRef") as u16,
                        char_shape_id: uint(s, "charPrIDRef") as u16,
                    },
                )
            })
            .collect();
        info.styles = by_id(items, 0, || Style {
            name: String::new(),
            en_name: String::new(),
            style_type: 0,
            next_style_id: 0,
            para_shape_id: 0,
            char_shape_id: 0,
        });
    }

    info
}

fn parse_border_fill(b: &Element, bin_ids: &BinIds) -> BorderFill {
    let mut bf = empty_border_fill();
    for (i, side) in ["leftBorder", "rightBorder", "topBorder", "bottomBorder"].iter().enumerate() {
        if let Some(s) = b.child(side) {
            bf.border_types[i] = line_type(s.attr("type").unwrap_or("NONE"));
            bf.border_widths[i] = line_width(s.attr("width").unwrap_or("0.1 mm"));
            bf.border_colors[i] = color_attr(s, "color");
        }
    }
    if let Some(brush) = b.child("fillBrush") {
        bf.fill = parse_fill_brush(brush, bin_ids);
    }
    bf
}

fn parse_fill_brush(brush: &Element, bin_ids: &BinIds) -> FillInfo {
    let mut fill = FillInfo::default();
    if let Some(w) = brush.child("winBrush") {
        fill.solid_color = w.attr("faceColor").and_then(parse_color);
    }
    if let Some(g) = brush.child("gradation") {
        let gradient_type = match g.attr("type").unwrap_or("LINEAR") {
            "RADIAL" => 2,
            "CONICAL" => 3,
            "SQUARE" => 4,
            _ => 1,
        };
        fill.gradient = Some(GradientFill {
            gradient_type,
            angle: int(g, "angle") as i16,
            center_x: int(g, "centerX") as i16,
            center_y: int(g, "centerY") as i16,
            blur: int(g, "step") as i16,
            colors: g.children_named("color").map(|c| color_attr(c, "value")).collect(),
            positions: Vec::new(),
        });
    }
    if let Some(ib) = brush.child("imgBrush") {
        if let Some(img) = ib.child("img") {
            if let Some(id) = img.attr("binaryItemIDRef").and_then(|r| bin_ids.get(r)) {
                fill.image_fill = Some(ImageFill {
                    fill_type: image_fill_mode(ib.attr("mode").unwrap_or("TILE")),
                    bin_item_id: id,
                    brightness: int(img, "bright") as i8,
                    contrast: int(img, "contrast") as i8,
                    effect: match img.attr("effect").unwrap_or("REAL_PIC") {
                        "GRAY_SCALE" => 1,
                        "BLACK_WHITE" => 2,
                        _ => 0,
                    },
                });
            }
        }
    }
    fill
}

fn parse_char_pr(c: &Element) -> CharShape {
    let mut cs = default_char_shape();
    let height = c.attr_i32("height").unwrap_or(1000);
    cs.font_sizes = [height; 7];
    cs.text_color = color_attr(c, "textColor");
    cs.emphasis = !matches!(c.attr("symMark"), None | Some("NONE"));
    if let Some(f) = c.child("fontRef") {
        for (i, l) in LANGS.iter().enumerate() {
            cs.face_name_ids[i] = uint(f, l) as u16;
        }
    }
    if let Some(r) = c.child("ratio") {
        for (i, l) in LANGS.iter().enumerate() {
            cs.width_ratios[i] = r.attr_i64(l).unwrap_or(100).clamp(0, 255) as u8;
        }
    }
    if let Some(s) = c.child("spacing") {
        cs.letter_spacing = int(s, "hangul").clamp(-128, 127) as i8;
    }
    cs.bold = c.child("bold").is_some();
    cs.italic = c.child("italic").is_some();
    cs.superscript = c.child("supscript").is_some();
    cs.subscript = c.child("subscript").is_some();
    if let Some(u) = c.child("underline") {
        cs.underline = !matches!(u.attr("type"), None | Some("NONE"));
        cs.underline_color = color_attr(u, "color");
    }
    if let Some(s) = c.child("strikeout") {
        // "3D" is what Hancom writes for text that is not struck through.
        cs.strikeout = !matches!(s.attr("shape"), None | Some("NONE") | Some("3D"));
        cs.strikeout_color = color_attr(s, "color");
    }
    cs
}

fn parse_para_pr(p: &Element) -> ParaShape {
    let mut ps = default_para_shape();
    ps.tab_def_id = uint(p, "tabPrIDRef") as u16;
    let kids = resolved_children(p);
    for k in kids {
        match k.name {
            "align" => {
                ps.alignment = match k.attr("horizontal").unwrap_or("JUSTIFY") {
                    "LEFT" => Alignment::Left,
                    "RIGHT" => Alignment::Right,
                    "CENTER" => Alignment::Center,
                    "DISTRIBUTE" => Alignment::Distribute,
                    "DISTRIBUTE_SPACE" => Alignment::DistributeSpace,
                    _ => Alignment::Justify,
                }
            }
            "heading" => {
                ps.head_type = match k.attr("type").unwrap_or("NONE") {
                    "OUTLINE" => 1,
                    "NUMBER" => 2,
                    "BULLET" => 3,
                    _ => 0,
                };
                ps.numbering_id = uint(k, "idRef") as u16;
                ps.head_level = uint(k, "level").min(9) as u8;
            }
            "margin" => {
                for m in k.elements() {
                    let v = int(m, "value");
                    match m.name {
                        "intent" | "indent" => ps.indent = v,
                        "left" => ps.left_margin = v,
                        "right" => ps.right_margin = v,
                        "prev" => ps.spacing_top = v,
                        "next" => ps.spacing_bottom = v,
                        _ => {}
                    }
                }
            }
            "lineSpacing" => {
                ps.line_spacing_type = match k.attr("type").unwrap_or("PERCENT") {
                    "FIXED" => 1,
                    "BETWEEN_LINES" => 2,
                    "AT_LEAST" => 3,
                    _ => 0,
                };
                ps.line_spacing = int(k, "value");
            }
            "border" => {
                ps.border_fill_id = uint(k, "borderFillIDRef") as u16;
                ps.border_spacing = [
                    int(k, "offsetLeft") as i16,
                    int(k, "offsetRight") as i16,
                    int(k, "offsetTop") as i16,
                    int(k, "offsetBottom") as i16,
                ];
            }
            _ => {}
        }
    }
    ps
}

fn parse_tab_pr(t: &Element) -> TabDef {
    let tabs = resolved_children(t)
        .into_iter()
        .filter(|c| c.name == "tabItem")
        .map(|c| TabItem {
            position: int(c, "pos") as u32,
            tab_type: match c.attr("type").unwrap_or("LEFT") {
                "RIGHT" => 1,
                "CENTER" => 2,
                "DECIMAL" => 3,
                _ => 0,
            },
            fill_type: if matches!(c.attr("leader"), None | Some("NONE")) { 0 } else { 1 },
        })
        .collect();
    TabDef { auto_left: flag(t, "autoTabLeft"), auto_right: flag(t, "autoTabRight"), tabs }
}

fn parse_numbering(n: &Element) -> Numbering {
    let mut heads: Vec<(u32, &Element)> = n.children_named("paraHead").map(|h| (uint(h, "level"), h)).collect();
    heads.sort_unstable_by_key(|(l, _)| *l);
    let levels = heads
        .iter()
        .map(|(_, h)| NumberingLevel { format_type: num_format(h.attr("numFormat").unwrap_or("DIGIT")), format_string: h.text() })
        .collect();
    let start_numbers = heads.iter().map(|(_, h)| h.attr_i64("start").unwrap_or(1).max(0) as u32).collect();
    Numbering { levels, start_number: uint(n, "start") as u16, start_numbers }
}

// ---------------------------------------------------------------------------
// sectionN.xml -> Section
// ---------------------------------------------------------------------------

struct SectionReader<'a> {
    bin_ids: &'a BinIds,
    page_def: PageDef,
    column_count: u16,
    headers: Vec<HeaderFooter>,
    footers: Vec<HeaderFooter>,
    footnotes: Vec<Footnote>,
    endnotes: Vec<Footnote>,
}

/// State while reading one paragraph.
struct ParaBuilder {
    para: Paragraph,
    chars: usize,
    embedded: Vec<ContentItem>,
    /// (fieldBegin id, index into para.hyperlinks) for links not yet closed
    open_links: Vec<(String, usize)>,
}

impl ParaBuilder {
    fn push_char(&mut self, c: char) {
        self.para.text.push(c);
        self.chars += 1;
    }

    fn push_str(&mut self, s: &str) {
        for c in s.chars() {
            match c {
                '\r' => {}
                '\t' | '\n' => self.push_char(c),
                c if (c as u32) < 0x20 => {}
                c => self.push_char(c),
            }
        }
    }
}

impl<'a> SectionReader<'a> {
    fn new(bin_ids: &'a BinIds) -> Self {
        SectionReader {
            bin_ids,
            page_def: PageDef::default(),
            column_count: 1,
            headers: Vec::new(),
            footers: Vec::new(),
            footnotes: Vec::new(),
            endnotes: Vec::new(),
        }
    }

    fn read(mut self, root: &Element) -> Section {
        let content = self.paragraphs(root);
        Section {
            page_def: self.page_def,
            content,
            headers: self.headers,
            footers: self.footers,
            footnotes: self.footnotes,
            endnotes: self.endnotes,
            column_count: self.column_count,
        }
    }

    /// Read the `hp:p` children of a section root or `hp:subList`.
    fn paragraphs(&mut self, container: &Element) -> Vec<ContentItem> {
        let mut items = Vec::new();
        for p in container.children_named("p") {
            let (para, embedded) = self.paragraph(p);
            items.push(ContentItem::Paragraph(para));
            items.extend(embedded);
        }
        items
    }

    fn sub_list(&mut self, e: &Element) -> Vec<ContentItem> {
        match e.child("subList") {
            Some(s) => self.paragraphs(s),
            None => Vec::new(),
        }
    }

    fn paragraph(&mut self, p: &Element) -> (Paragraph, Vec<ContentItem>) {
        let mut b = ParaBuilder {
            para: Paragraph {
                text: String::new(),
                char_shape_id: 0,
                para_shape_id: uint(p, "paraPrIDRef") as u16,
                char_shapes: Vec::new(),
                hyperlinks: Vec::new(),
                notes: Vec::new(),
                auto_numbers: Vec::new(),
                rubies: Vec::new(),
                floating: Vec::new(),
            },
            chars: 0,
            embedded: Vec::new(),
            open_links: Vec::new(),
        };

        let mut first = true;
        for run in p.children_named("run") {
            let cs = uint(run, "charPrIDRef");
            if first {
                b.para.char_shape_id = cs;
                first = false;
            }
            match b.para.char_shapes.last_mut() {
                Some(last) if last.char_shape_id == cs => {}
                Some(last) if last.start_pos as usize == b.chars => last.char_shape_id = cs,
                _ => b.para.char_shapes.push(TextRun { start_pos: b.chars as u32, char_shape_id: cs }),
            }
            for item in run.elements() {
                self.run_item(item, &mut b);
            }
        }
        (b.para, b.embedded)
    }

    fn run_item(&mut self, e: &Element, b: &mut ParaBuilder) {
        match e.name {
            "t" => {
                for n in &e.children {
                    match n {
                        Node::Text(s) => b.push_str(s),
                        Node::Element(inl) => match inl.name {
                            "tab" => b.push_char('\t'),
                            "lineBreak" => b.push_char('\n'),
                            "nbSpace" | "fwSpace" => b.push_char(' '),
                            "hyphen" => b.push_char('-'),
                            // Track-change and highlight markers wrap text that
                            // is still there; deleted text is dropped.
                            "deleteBegin" | "deleteEnd" | "insertBegin" | "insertEnd" | "markpenBegin"
                            | "markpenEnd" | "titleMark" => {}
                            _ => b.push_str(&inl.text()),
                        },
                    }
                }
            }
            "ctrl" => {
                for c in e.elements() {
                    self.run_item(c, b);
                }
            }
            "secPr" => self.sec_pr(e),
            "colPr" => {
                let n = uint(e, "colCount") as u16;
                if n > 0 {
                    self.column_count = n;
                }
            }
            "header" | "footer" => {
                let page_kind = match e.attr("applyPageType").unwrap_or("BOTH") {
                    "EVEN" => 1,
                    "ODD" => 2,
                    _ => 0,
                };
                let content = self.sub_list(e);
                let list = if e.name == "header" { &mut self.headers } else { &mut self.footers };
                if let Some(existing) = list.iter_mut().find(|h| h.page_kind == page_kind) {
                    existing.content = content;
                } else {
                    list.push(HeaderFooter { page_kind, content });
                }
            }
            "footNote" | "endNote" => {
                let content = self.sub_list(e);
                let endnote = e.name == "endNote";
                let list = if endnote { &mut self.endnotes } else { &mut self.footnotes };
                list.push(Footnote { content });
                let number = list.len();
                b.para.notes.push(NoteRef { char_pos: b.chars, number, endnote });
            }
            "autoNum" => {
                let text = e.attr("num").unwrap_or("").to_string();
                b.para.auto_numbers.push(AutoNumber { char_pos: b.chars, text });
            }
            "fieldBegin" => {
                if e.attr("type") == Some("HYPERLINK") {
                    let param = |name: &str| {
                        e.find("parameters").and_then(|ps| {
                            ps.elements().find(|x| x.attr("name") == Some(name)).map(|x| x.text())
                        })
                    };
                    let url = param("Command")
                        .map(|c| crate::section::extract_hyperlink_url(&c))
                        .filter(|u| !u.is_empty())
                        .or_else(|| param("Path"))
                        .unwrap_or_default();
                    if !url.is_empty() {
                        b.para.hyperlinks.push(Hyperlink { char_pos: b.chars, end_pos: None, url });
                        if let Some(id) = e.attr("id") {
                            b.open_links.push((id.to_string(), b.para.hyperlinks.len() - 1));
                        }
                    }
                }
            }
            "fieldEnd" => {
                let begin = e.attr("beginIDRef").unwrap_or("");
                if let Some(k) = b.open_links.iter().position(|(id, _)| id == begin) {
                    let (_, i) = b.open_links.remove(k);
                    b.para.hyperlinks[i].end_pos = Some(b.chars);
                }
            }
            "dutmal" => {
                let ruby = RubyText {
                    char_pos: b.chars,
                    main_text: e.child("mainText").map(|m| m.text()).unwrap_or_default(),
                    sub_text: e.child("subText").map(|m| m.text()).unwrap_or_default(),
                    position: match e.attr("posType").unwrap_or("TOP") {
                        "BOTTOM" => 1,
                        "CENTER" => 2,
                        _ => 0,
                    },
                    alignment: match e.attr("align").unwrap_or("CENTER") {
                        "JUSTIFY" => 0,
                        "LEFT" => 1,
                        "RIGHT" => 2,
                        "DISTRIBUTE" | "DISTRIBUTE_SPACE" => 4,
                        _ => 3,
                    },
                };
                b.para.rubies.push(ruby);
            }
            // Overlapped characters (e.g. a circled digit) show their text.
            "compose" => b.push_str(&e.attr_text("composeText").unwrap_or_default()),
            "tbl" => {
                let caption = self.caption(e);
                let t = self.table(e);
                b.embedded.extend(place_inline(vec![ContentItem::Table(t)], caption));
            }
            _ => {
                for (item, as_char) in self.shape(e) {
                    if as_char {
                        b.embedded.push(item);
                    } else {
                        b.para.floating.push(item);
                    }
                }
            }
        }
    }

    fn sec_pr(&mut self, e: &Element) {
        if let Some(pp) = e.child("pagePr") {
            let pd = &mut self.page_def;
            pd.width = uint(pp, "width");
            pd.height = uint(pp, "height");
            // OWPML names are odd: WIDELY is portrait, NARROWLY is landscape.
            pd.landscape = pp.attr("landscape") == Some("NARROWLY");
            if let Some(m) = pp.child("margin") {
                pd.left_margin = uint(m, "left");
                pd.right_margin = uint(m, "right");
                pd.top_margin = uint(m, "top");
                pd.bottom_margin = uint(m, "bottom");
                pd.header_margin = uint(m, "header");
                pd.footer_margin = uint(m, "footer");
                pd.gutter = uint(m, "gutter");
            }
        }
        if let Some(pbf) = e.children_named("pageBorderFill").next() {
            self.page_def.page_border_fill_id = uint(pbf, "borderFillIDRef") as u16;
        }
    }

    fn table(&mut self, t: &Element) -> Table {
        let mut default_margins = [0u16; 4];
        if let Some(m) = t.child("inMargin") {
            default_margins = [uint(m, "left") as u16, uint(m, "right") as u16, uint(m, "top") as u16, uint(m, "bottom") as u16];
        }
        let mut cells = Vec::new();
        for (r, tr) in t.children_named("tr").enumerate() {
            for (c, tc) in tr.children_named("tc").enumerate() {
                let addr = tc.child("cellAddr");
                let span = tc.child("cellSpan");
                let sz = tc.child("cellSz");
                let margins = tc
                    .child("cellMargin")
                    .map(|m| [uint(m, "left") as u16, uint(m, "right") as u16, uint(m, "top") as u16, uint(m, "bottom") as u16])
                    .unwrap_or(default_margins);
                let sub = tc.child("subList");
                cells.push(Cell {
                    col: addr.map(|a| uint(a, "colAddr")).unwrap_or(c as u32) as u16,
                    row: addr.map(|a| uint(a, "rowAddr")).unwrap_or(r as u32) as u16,
                    col_span: span.map(|s| uint(s, "colSpan")).unwrap_or(1).max(1) as u16,
                    row_span: span.map(|s| uint(s, "rowSpan")).unwrap_or(1).max(1) as u16,
                    width: sz.map(|s| uint(s, "width")).unwrap_or(0),
                    height: sz.map(|s| uint(s, "height")).unwrap_or(0),
                    margins,
                    border_fill_id: uint(tc, "borderFillIDRef") as u16,
                    vert_align: match sub.and_then(|s| s.attr("vertAlign")).unwrap_or("TOP") {
                        "CENTER" => 1,
                        "BOTTOM" => 2,
                        _ => 0,
                    },
                    content: sub.map(|s| self.paragraphs(s)).unwrap_or_default(),
                });
            }
        }
        let row_count = t.attr_i64("rowCnt").map(|v| v.max(0) as u16).unwrap_or_else(|| {
            cells.iter().map(|c| c.row + c.row_span).max().unwrap_or(0)
        });
        let col_count = t.attr_i64("colCnt").map(|v| v.max(0) as u16).unwrap_or_else(|| {
            cells.iter().map(|c| c.col + c.col_span).max().unwrap_or(0)
        });
        Table {
            row_count,
            col_count,
            cell_spacing: uint(t, "cellSpacing") as u16,
            cells,
            border_fill_id: uint(t, "borderFillIDRef") as u16,
            default_margins,
            row_heights: t.children_named("tr").map(|tr| tr.children_named("tc").count() as u16).collect(),
        }
    }

    fn caption(&mut self, e: &Element) -> Option<Caption> {
        let c = e.child("caption")?;
        Some(Caption {
            side: match c.attr("side") {
                Some("LEFT") => Side::Left,
                Some("RIGHT") => Side::Right,
                Some("TOP") => Side::Top,
                _ => Side::Bottom,
            },
            width: uint(c, "width"),
            gap: uint(c, "gap"),
            content: self.sub_list(c),
        })
    }

    /// Drawing objects with their caption. Returns each item with its
    /// treat-as-char flag.
    fn shape(&mut self, e: &Element) -> Vec<(ContentItem, bool)> {
        let (width, height) = match e.child("sz") {
            Some(sz) => (uint(sz, "width"), uint(sz, "height")),
            None => e.child("curSz").map(|s| (uint(s, "width"), uint(s, "height"))).unwrap_or((0, 0)),
        };
        let position = gso_position(e);
        let as_char = position.as_char;

        let items = match e.name {
            "pic" => {
                let id = e
                    .find("img")
                    .and_then(|img| img.attr("binaryItemIDRef"))
                    .and_then(|r| self.bin_ids.get(r))
                    .unwrap_or(0);
                vec![ContentItem::Picture(Picture { bin_data_id: id, width, height, position })]
            }
            "equation" => vec![ContentItem::Equation(Equation {
                script: e.child("script").map(|s| s.text()).unwrap_or_default().trim_end().to_string(),
                width,
                height,
                font_size: uint(e, "baseUnit"),
                color: color_attr(e, "textColor"),
                position,
            })],
            "rect" | "ellipse" | "arc" | "polygon" | "curve" | "line" | "connectLine" | "textart" => {
                if let Some(dt) = e.child("drawText") {
                    let content = self.sub_list(dt);
                    vec![ContentItem::TextBox(TextBox { width, height, content, position })]
                } else {
                    let shape_type = match e.name {
                        "line" | "connectLine" => DrawingType::Line,
                        "ellipse" => DrawingType::Ellipse,
                        "arc" => DrawingType::Arc,
                        "polygon" => DrawingType::Polygon,
                        "curve" => DrawingType::Curve,
                        _ => DrawingType::Rectangle,
                    };
                    vec![ContentItem::Drawing(Drawing { shape_type, width, height, position })]
                }
            }
            "container" => {
                // A group: its members carry their own geometry but are placed
                // with the group, so they inherit its treat-as-char flag.
                let mut out = Vec::new();
                for c in e.elements() {
                    out.extend(self.shape(c).into_iter().map(|(item, _)| item));
                }
                out
            }
            _ => Vec::new(),
        };
        let caption = self.caption(e);
        let items = if as_char {
            place_inline(items, caption)
        } else {
            place_floating(items, caption, width, height, position)
        };
        items.into_iter().map(|item| (item, as_char)).collect()
    }
}

fn gso_position(e: &Element) -> GsoPosition {
    let mut pos = GsoPosition { z_order: int(e, "zOrder"), ..Default::default() };
    if let Some(p) = e.child("pos") {
        pos.as_char = flag(p, "treatAsChar");
        pos.vert_offset = int(p, "vertOffset");
        pos.horiz_offset = int(p, "horzOffset");
        pos.vert_ref = match p.attr("vertRelTo").unwrap_or("PARA") {
            "PAPER" => 0,
            "PAGE" => 1,
            _ => 2,
        };
        pos.horiz_ref = match p.attr("horzRelTo").unwrap_or("PARA") {
            "PAPER" => 0,
            "PAGE" => 1,
            "COLUMN" => 2,
            _ => 3,
        };
    } else {
        // Group members have no hp:pos; they live inside their container.
        pos.as_char = true;
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_colorref() {
        assert_eq!(parse_color("#FF0000"), Some(0x0000FF));
        assert_eq!(parse_color("#0000FF"), Some(0xFF0000));
        assert_eq!(parse_color("none"), None);
    }

    #[test]
    fn widths_map_to_codes() {
        assert_eq!(line_width("0.1 mm"), 0);
        assert_eq!(line_width("0.12 mm"), 1);
        assert_eq!(line_width("0.5 mm"), 7);
        assert_eq!(line_width("5.0 mm"), 15);
    }

    #[test]
    fn paragraph_text_and_controls() {
        let x = r#"<hs:sec xmlns:hs="s" xmlns:hp="p"><hp:p paraPrIDRef="3"><hp:run charPrIDRef="1"><hp:t>A<hp:tab/>B<hp:lineBreak/>C</hp:t></hp:run><hp:run charPrIDRef="2"><hp:ctrl><hp:fieldBegin id="9" type="HYPERLINK"><hp:parameters><hp:stringParam name="Command">https\://example.com;1;0;0;</hp:stringParam></hp:parameters></hp:fieldBegin></hp:ctrl><hp:t>link</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="9"/></hp:ctrl><hp:t>!</hp:t></hp:run></hp:p></hs:sec>"#;
        let root = xml::parse(x).unwrap();
        let ids = BinIds(Vec::new());
        let sec = SectionReader::new(&ids).read(&root);
        let p = match &sec.content[0] {
            ContentItem::Paragraph(p) => p,
            _ => panic!(),
        };
        assert_eq!(p.text, "A\tB\nClink!");
        assert_eq!(p.para_shape_id, 3);
        assert_eq!(p.char_shapes.len(), 2);
        assert_eq!(p.char_shapes[1].start_pos, 5);
        assert_eq!(p.hyperlinks[0].url, "https://example.com");
        assert_eq!(p.hyperlinks[0].char_pos, 5);
        assert_eq!(p.hyperlinks[0].end_pos, Some(9));
    }
}
