// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Captions of tables, pictures and other drawing objects.
//!
//! A caption is a paragraph list that belongs to an object. The document
//! model has no separate slot for it: the caption becomes ordinary content
//! right before or after its object, on the side the document asks for.

use crate::model::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    fn before(self) -> bool {
        matches!(self, Side::Left | Side::Top)
    }
}

pub(crate) struct Caption {
    pub side: Side,
    /// Width for captions on the left or right, HWPUNIT.
    pub width: u32,
    /// Space between the caption and the object, HWPUNIT.
    pub gap: u32,
    pub content: Vec<ContentItem>,
}

impl Caption {
    /// Hancom keeps an empty paragraph in captions that were never filled in.
    fn is_blank(&self) -> bool {
        self.content.iter().all(|c| match c {
            ContentItem::Paragraph(p) => {
                p.text.trim().is_empty()
                    && p.auto_numbers.is_empty()
                    && p.notes.is_empty()
                    && p.rubies.is_empty()
                    && p.floating.is_empty()
            }
            _ => false,
        })
    }
}

/// Put a caption next to an object that sits in the text flow.
pub(crate) fn place_inline(mut items: Vec<ContentItem>, caption: Option<Caption>) -> Vec<ContentItem> {
    let Some(mut cap) = caption.filter(|c| !c.is_blank()) else {
        return items;
    };
    if cap.side.before() {
        cap.content.append(&mut items);
        cap.content
    } else {
        items.append(&mut cap.content);
        items
    }
}

/// Put a caption next to a floating object. It becomes a text box of its own
/// beside the object, so the two don't cover each other in HTML.
pub(crate) fn place_floating(
    mut items: Vec<ContentItem>,
    caption: Option<Caption>,
    width: u32,
    height: u32,
    position: GsoPosition,
) -> Vec<ContentItem> {
    let Some(cap) = caption.filter(|c| !c.is_blank()) else {
        return items;
    };
    // The file has no caption height: allow 18 pt a paragraph, plus padding.
    let sideways = matches!(cap.side, Side::Left | Side::Right);
    let (cap_w, cap_h) = if sideways { (cap.width, height) } else { (width, 1000 + 1800 * cap.content.len() as u32) };
    let offset = |size: u32| size.saturating_add(cap.gap).min(i32::MAX as u32) as i32;

    let mut cap_pos = position;
    match cap.side {
        Side::Right => cap_pos.horiz_offset = cap_pos.horiz_offset.saturating_add(offset(width)),
        Side::Bottom => cap_pos.vert_offset = cap_pos.vert_offset.saturating_add(offset(height)),
        // The caption takes the object's corner and the object moves over.
        Side::Left => items.iter_mut().for_each(|i| shift(i, offset(cap_w), 0)),
        Side::Top => items.iter_mut().for_each(|i| shift(i, 0, offset(cap_h))),
    }
    let before = cap.side.before();
    let text = ContentItem::TextBox(TextBox { width: cap_w, height: cap_h, content: cap.content, position: cap_pos });
    if before {
        items.insert(0, text);
    } else {
        items.push(text);
    }
    items
}

fn shift(item: &mut ContentItem, dx: i32, dy: i32) {
    let pos = match item {
        ContentItem::Picture(p) => &mut p.position,
        ContentItem::TextBox(t) => &mut t.position,
        ContentItem::Equation(e) => &mut e.position,
        ContentItem::Drawing(d) => &mut d.position,
        ContentItem::Paragraph(_) | ContentItem::Table(_) => return,
    };
    pos.horiz_offset = pos.horiz_offset.saturating_add(dx);
    pos.vert_offset = pos.vert_offset.saturating_add(dy);
}
