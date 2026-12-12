// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// HWP tagged data record.
///
/// Record header is 32 bits:
///   - Tag ID:  bits 0-9   (10 bits)
///   - Level:   bits 10-19 (10 bits)
///   - Size:    bits 20-31 (12 bits)
///
/// If size == 0xFFF (4095), an additional DWORD follows with the real size.

pub const HWPTAG_BEGIN: u16 = 0x010;

// DocInfo tags
pub const HWPTAG_DOCUMENT_PROPERTIES: u16 = HWPTAG_BEGIN;
pub const HWPTAG_ID_MAPPINGS: u16 = HWPTAG_BEGIN + 1;
pub const HWPTAG_BIN_DATA: u16 = HWPTAG_BEGIN + 2;
pub const HWPTAG_FACE_NAME: u16 = HWPTAG_BEGIN + 3;
pub const HWPTAG_BORDER_FILL: u16 = HWPTAG_BEGIN + 4;
pub const HWPTAG_CHAR_SHAPE: u16 = HWPTAG_BEGIN + 5;
pub const HWPTAG_TAB_DEF: u16 = HWPTAG_BEGIN + 6;
pub const HWPTAG_NUMBERING: u16 = HWPTAG_BEGIN + 7;
pub const HWPTAG_BULLET: u16 = HWPTAG_BEGIN + 8;
pub const HWPTAG_PARA_SHAPE: u16 = HWPTAG_BEGIN + 9;
pub const HWPTAG_STYLE: u16 = HWPTAG_BEGIN + 10;
pub const HWPTAG_DOC_DATA: u16 = HWPTAG_BEGIN + 11;
pub const HWPTAG_DISTRIBUTE_DOC_DATA: u16 = HWPTAG_BEGIN + 12;
pub const HWPTAG_COMPATIBLE_DOCUMENT: u16 = HWPTAG_BEGIN + 14;
pub const HWPTAG_LAYOUT_COMPATIBILITY: u16 = HWPTAG_BEGIN + 15;

// Body tags
pub const HWPTAG_PARA_HEADER: u16 = HWPTAG_BEGIN + 50;
pub const HWPTAG_PARA_TEXT: u16 = HWPTAG_BEGIN + 51;
pub const HWPTAG_PARA_CHAR_SHAPE: u16 = HWPTAG_BEGIN + 52;
pub const HWPTAG_PARA_LINE_SEG: u16 = HWPTAG_BEGIN + 53;
pub const HWPTAG_PARA_RANGE_TAG: u16 = HWPTAG_BEGIN + 54;
pub const HWPTAG_CTRL_HEADER: u16 = HWPTAG_BEGIN + 55;
pub const HWPTAG_LIST_HEADER: u16 = HWPTAG_BEGIN + 56;
pub const HWPTAG_PAGE_DEF: u16 = HWPTAG_BEGIN + 57;
pub const HWPTAG_FOOTNOTE_SHAPE: u16 = HWPTAG_BEGIN + 58;
pub const HWPTAG_PAGE_BORDER_FILL: u16 = HWPTAG_BEGIN + 59;
pub const HWPTAG_SHAPE_COMPONENT: u16 = HWPTAG_BEGIN + 60;
pub const HWPTAG_TABLE: u16 = HWPTAG_BEGIN + 61;
pub const HWPTAG_SHAPE_COMPONENT_LINE: u16 = HWPTAG_BEGIN + 62;
pub const HWPTAG_SHAPE_COMPONENT_RECTANGLE: u16 = HWPTAG_BEGIN + 63;
pub const HWPTAG_SHAPE_COMPONENT_ELLIPSE: u16 = HWPTAG_BEGIN + 64;
pub const HWPTAG_SHAPE_COMPONENT_ARC: u16 = HWPTAG_BEGIN + 65;
pub const HWPTAG_SHAPE_COMPONENT_POLYGON: u16 = HWPTAG_BEGIN + 66;
pub const HWPTAG_SHAPE_COMPONENT_CURVE: u16 = HWPTAG_BEGIN + 67;
pub const HWPTAG_SHAPE_COMPONENT_OLE: u16 = HWPTAG_BEGIN + 68;
pub const HWPTAG_SHAPE_COMPONENT_PICTURE: u16 = HWPTAG_BEGIN + 69;
pub const HWPTAG_SHAPE_COMPONENT_CONTAINER: u16 = HWPTAG_BEGIN + 70;
pub const HWPTAG_CTRL_DATA: u16 = HWPTAG_BEGIN + 71;
pub const HWPTAG_EQEDIT: u16 = HWPTAG_BEGIN + 72;
pub const HWPTAG_SHAPE_COMPONENT_TEXTART: u16 = HWPTAG_BEGIN + 74;
pub const HWPTAG_FORM_OBJECT: u16 = HWPTAG_BEGIN + 75;
pub const HWPTAG_MEMO_SHAPE: u16 = HWPTAG_BEGIN + 76;
pub const HWPTAG_MEMO_LIST: u16 = HWPTAG_BEGIN + 77;
pub const HWPTAG_FORBIDDEN_CHAR: u16 = HWPTAG_BEGIN + 78;
pub const HWPTAG_CHART_DATA: u16 = HWPTAG_BEGIN + 79;
pub const HWPTAG_TRACK_CHANGE: u16 = HWPTAG_BEGIN + 80;
pub const HWPTAG_TRACK_CHANGE_AUTHOR: u16 = HWPTAG_BEGIN + 81;
pub const HWPTAG_VIDEO_DATA: u16 = HWPTAG_BEGIN + 82;
pub const HWPTAG_SHAPE_COMPONENT_UNKNOWN: u16 = HWPTAG_BEGIN + 99;

#[derive(Debug, Clone)]
pub struct Record {
    pub tag_id: u16,
    pub level: u16,
    pub data: Vec<u8>,
}

impl Record {
    pub fn tag_name(&self) -> &'static str {
        match self.tag_id {
            HWPTAG_DOCUMENT_PROPERTIES => "DOCUMENT_PROPERTIES",
            HWPTAG_ID_MAPPINGS => "ID_MAPPINGS",
            HWPTAG_BIN_DATA => "BIN_DATA",
            HWPTAG_FACE_NAME => "FACE_NAME",
            HWPTAG_BORDER_FILL => "BORDER_FILL",
            HWPTAG_CHAR_SHAPE => "CHAR_SHAPE",
            HWPTAG_TAB_DEF => "TAB_DEF",
            HWPTAG_NUMBERING => "NUMBERING",
            HWPTAG_BULLET => "BULLET",
            HWPTAG_PARA_SHAPE => "PARA_SHAPE",
            HWPTAG_STYLE => "STYLE",
            HWPTAG_DOC_DATA => "DOC_DATA",
            HWPTAG_DISTRIBUTE_DOC_DATA => "DISTRIBUTE_DOC_DATA",
            HWPTAG_COMPATIBLE_DOCUMENT => "COMPATIBLE_DOCUMENT",
            HWPTAG_LAYOUT_COMPATIBILITY => "LAYOUT_COMPATIBILITY",
            HWPTAG_PARA_HEADER => "PARA_HEADER",
            HWPTAG_PARA_TEXT => "PARA_TEXT",
            HWPTAG_PARA_CHAR_SHAPE => "PARA_CHAR_SHAPE",
            HWPTAG_PARA_LINE_SEG => "PARA_LINE_SEG",
            HWPTAG_PARA_RANGE_TAG => "PARA_RANGE_TAG",
            HWPTAG_CTRL_HEADER => "CTRL_HEADER",
            HWPTAG_LIST_HEADER => "LIST_HEADER",
            HWPTAG_PAGE_DEF => "PAGE_DEF",
            HWPTAG_FOOTNOTE_SHAPE => "FOOTNOTE_SHAPE",
            HWPTAG_PAGE_BORDER_FILL => "PAGE_BORDER_FILL",
            HWPTAG_SHAPE_COMPONENT => "SHAPE_COMPONENT",
            HWPTAG_TABLE => "TABLE",
            HWPTAG_SHAPE_COMPONENT_LINE => "SHAPE_COMPONENT_LINE",
            HWPTAG_SHAPE_COMPONENT_RECTANGLE => "SHAPE_COMPONENT_RECTANGLE",
            HWPTAG_SHAPE_COMPONENT_ELLIPSE => "SHAPE_COMPONENT_ELLIPSE",
            HWPTAG_SHAPE_COMPONENT_ARC => "SHAPE_COMPONENT_ARC",
            HWPTAG_SHAPE_COMPONENT_POLYGON => "SHAPE_COMPONENT_POLYGON",
            HWPTAG_SHAPE_COMPONENT_CURVE => "SHAPE_COMPONENT_CURVE",
            HWPTAG_SHAPE_COMPONENT_OLE => "SHAPE_COMPONENT_OLE",
            HWPTAG_SHAPE_COMPONENT_PICTURE => "SHAPE_COMPONENT_PICTURE",
            HWPTAG_SHAPE_COMPONENT_CONTAINER => "SHAPE_COMPONENT_CONTAINER",
            HWPTAG_CTRL_DATA => "CTRL_DATA",
            HWPTAG_EQEDIT => "EQEDIT",
            HWPTAG_SHAPE_COMPONENT_TEXTART => "SHAPE_COMPONENT_TEXTART",
            HWPTAG_FORM_OBJECT => "FORM_OBJECT",
            HWPTAG_MEMO_SHAPE => "MEMO_SHAPE",
            HWPTAG_MEMO_LIST => "MEMO_LIST",
            HWPTAG_FORBIDDEN_CHAR => "FORBIDDEN_CHAR",
            HWPTAG_CHART_DATA => "CHART_DATA",
            HWPTAG_TRACK_CHANGE => "TRACK_CHANGE",
            HWPTAG_TRACK_CHANGE_AUTHOR => "TRACK_CHANGE_AUTHOR",
            HWPTAG_VIDEO_DATA => "VIDEO_DATA",
            HWPTAG_SHAPE_COMPONENT_UNKNOWN => "SHAPE_COMPONENT_UNKNOWN",
            _ => "UNKNOWN",
        }
    }
}

/// Parse a stream of bytes into a list of records.
pub fn parse_records(data: &[u8]) -> Result<Vec<Record>, Box<dyn std::error::Error>> {
    let mut records = Vec::new();
    let mut pos = 0;

    while pos + 4 <= data.len() {
        let header = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        pos += 4;

        let tag_id = (header & 0x3FF) as u16;
        let level = ((header >> 10) & 0x3FF) as u16;
        let size_field = (header >> 20) & 0xFFF;

        let size = if size_field == 0xFFF {
            // Extended size: next DWORD is the real size
            if pos + 4 > data.len() {
                return Err("Unexpected end of data reading extended size".into());
            }
            let ext_size =
                u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
            pos += 4;
            ext_size as usize
        } else {
            size_field as usize
        };

        if pos + size > data.len() {
            return Err(format!(
                "Record at offset {} claims size {} but only {} bytes remain (tag=0x{:03X}/{})",
                pos - 4,
                size,
                data.len() - pos,
                tag_id,
                Record {
                    tag_id,
                    level,
                    data: vec![]
                }
                .tag_name()
            )
            .into());
        }

        let record_data = data[pos..pos + size].to_vec();
        pos += size;

        records.push(Record {
            tag_id,
            level,
            data: record_data,
        });
    }

    Ok(records)
}
