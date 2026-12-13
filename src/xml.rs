// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Small XML reader that builds an element tree.
//!
//! Written for OWPML (HWPX) parts: namespace prefixes are dropped from
//! element and attribute names, DTDs are skipped and never expanded, and only
//! the predefined and numeric character references are decoded.
//!
//! The tree borrows names and text from the source string, and attributes
//! are only parsed when asked for, so building it allocates little more
//! than the element vectors.

use std::borrow::Cow;

const MAX_DEPTH: usize = 512;

#[derive(Debug, Clone)]
pub enum Node<'a> {
    Element(Element<'a>),
    Text(Cow<'a, str>),
}

#[derive(Debug, Clone, Default)]
pub struct Element<'a> {
    /// Local name, without namespace prefix.
    pub name: &'a str,
    /// The start tag's text after the name, parsed on demand by `attr`.
    raw_attrs: &'a str,
    pub children: Vec<Node<'a>>,
}

impl<'a> Element<'a> {
    /// Raw attribute value by local name, without decoding character
    /// references. Fine for numbers, ids and enum values; use `attr_text`
    /// for free text.
    pub fn attr(&self, name: &str) -> Option<&'a str> {
        let mut rest = self.raw_attrs;
        loop {
            rest = rest.trim_start();
            let eq = rest.find('=')?;
            let key = rest[..eq].trim();
            let after = rest[eq + 1..].trim_start();
            let q = *after.as_bytes().first()?;
            if q != b'"' && q != b'\'' {
                return None;
            }
            let close = after[1..].find(q as char)?;
            if local(key) == name && !key.starts_with("xmlns") {
                return Some(&after[1..1 + close]);
            }
            rest = &after[close + 2..];
        }
    }

    /// Attribute value with character references decoded.
    pub fn attr_text(&self, name: &str) -> Option<Cow<'a, str>> {
        self.attr(name).map(decode_entities)
    }

    /// Integer attribute. A fractional part, if any, is dropped.
    pub fn attr_i64(&self, name: &str) -> Option<i64> {
        let v = self.attr(name)?.trim();
        let int_part = v.split('.').next().unwrap_or(v);
        int_part.parse::<i64>().ok()
    }

    /// Integer attribute stored as a 32-bit value. Hancom writes some signed
    /// values as unsigned (e.g. 4294967295 for -1), so wrap to i32.
    pub fn attr_i32(&self, name: &str) -> Option<i32> {
        self.attr_i64(name).map(|v| v as i32)
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element<'a>> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element<'a>> {
        self.elements().find(|e| e.name == name)
    }

    pub fn children_named<'s>(&'s self, name: &'s str) -> impl Iterator<Item = &'s Element<'a>> + 's {
        self.elements().filter(move |e| e.name == name)
    }

    /// First descendant (depth first) with this name.
    pub fn find(&self, name: &str) -> Option<&Element<'a>> {
        for e in self.elements() {
            if e.name == name {
                return Some(e);
            }
            if let Some(f) = e.find(name) {
                return Some(f);
            }
        }
        None
    }

    /// All text content below this element, concatenated.
    pub fn text(&self) -> String {
        let mut s = String::new();
        self.collect_text(&mut s);
        s
    }

    fn collect_text(&self, out: &mut String) {
        for n in &self.children {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::Element(e) => e.collect_text(out),
            }
        }
    }
}

fn local(name: &str) -> &str {
    match name.rfind(':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

fn decode_entities(s: &str) -> Cow<'_, str> {
    if !s.contains('&') {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = match rest.find(';') {
            Some(e) if e <= 12 => e,
            _ => {
                out.push('&');
                rest = &rest[1..];
                continue;
            }
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn find_from(b: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let n = needle.len();
    if n == 0 || from >= b.len() {
        return None;
    }
    let first = needle[0];
    let mut i = from;
    while i + n <= b.len() {
        match b[i..].iter().position(|&c| c == first) {
            Some(p) => {
                i += p;
                if i + n <= b.len() && &b[i..i + n] == needle {
                    return Some(i);
                }
                i += 1;
            }
            None => return None,
        }
    }
    None
}

/// Parse a document and return its root element.
pub fn parse(src: &str) -> Result<Element<'_>, String> {
    parse_skipping(src, &[])
}

/// Parse a document, dropping every element whose local name is in `skip`
/// (with everything inside it) without building it. Used for large parts
/// of the file that carry no content, such as cached line layouts.
pub fn parse_skipping<'a>(src: &'a str, skip: &[&str]) -> Result<Element<'a>, String> {
    let b = src.as_bytes();
    let n = b.len();
    let mut i = 0;
    // Stack of open elements; index 0 is a synthetic document node.
    let mut stack: Vec<Element<'a>> = vec![Element::default()];

    while i < n {
        if b[i] != b'<' {
            let start = i;
            i = b[i..].iter().position(|&c| c == b'<').map_or(n, |p| i + p);
            if stack.len() > 1 {
                let text = decode_entities(&src[start..i]);
                stack.last_mut().unwrap().children.push(Node::Text(text));
            }
            continue;
        }
        let next = b.get(i + 1).copied().unwrap_or(0);
        if next == b'?' {
            i = find_from(b, i, b"?>").map(|e| e + 2).ok_or("XML: unterminated processing instruction")?;
        } else if next == b'!' {
            if b[i..].starts_with(b"<!--") {
                i = find_from(b, i, b"-->").map(|e| e + 3).ok_or("XML: unterminated comment")?;
            } else if b[i..].starts_with(b"<![CDATA[") {
                let e = find_from(b, i, b"]]>").ok_or("XML: unterminated CDATA")?;
                if stack.len() > 1 {
                    stack.last_mut().unwrap().children.push(Node::Text(Cow::Borrowed(&src[i + 9..e])));
                }
                i = e + 3;
            } else {
                // DOCTYPE (possibly with an internal subset in brackets).
                let mut depth = 0i32;
                let mut j = i + 2;
                while j < n {
                    match b[j] {
                        b'[' => depth += 1,
                        b']' => depth -= 1,
                        b'>' if depth <= 0 => break,
                        _ => {}
                    }
                    j += 1;
                }
                i = j + 1;
            }
        } else if next == b'/' {
            let e = find_from(b, i, b">").ok_or("XML: unterminated end tag")?;
            let name = local(src[i + 2..e].trim());
            if stack.len() <= 1 {
                return Err("XML: unexpected end tag".into());
            }
            let el = stack.pop().unwrap();
            if el.name != name {
                return Err(format!("XML: mismatched end tag </{}> for <{}>", name, el.name));
            }
            stack.last_mut().unwrap().children.push(Node::Element(el));
            i = e + 1;
        } else {
            // Start tag: scan to the closing '>' outside quoted values.
            let mut j = i + 1;
            let mut quote = 0u8;
            while j < n {
                let c = b[j];
                if quote != 0 {
                    if c == quote {
                        quote = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = c;
                } else if c == b'>' {
                    break;
                }
                j += 1;
            }
            if j >= n {
                return Err("XML: unterminated start tag".into());
            }
            let self_closing = b[j - 1] == b'/';
            let inner = &src[i + 1..if self_closing { j - 1 } else { j }];
            let raw_name = inner.split(|c: char| c.is_ascii_whitespace()).next().unwrap_or("");
            if !skip.is_empty() && skip.contains(&local(raw_name)) {
                i = j + 1;
                if !self_closing {
                    let close = format!("</{}", raw_name);
                    let e = find_from(b, i, close.as_bytes()).ok_or("XML: unterminated skipped element")?;
                    i = find_from(b, e, b">").map(|x| x + 1).ok_or("XML: unterminated end tag")?;
                }
                continue;
            }
            let el = parse_tag(inner)?;
            i = j + 1;
            if self_closing {
                stack.last_mut().unwrap().children.push(Node::Element(el));
            } else {
                if stack.len() > MAX_DEPTH {
                    return Err("XML: nesting too deep".into());
                }
                stack.push(el);
            }
        }
    }

    if stack.len() != 1 {
        return Err("XML: unclosed elements at end of document".into());
    }
    let doc = stack.pop().unwrap();
    doc.children
        .into_iter()
        .find_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
        .ok_or_else(|| "XML: no root element".to_string())
}

fn parse_tag(inner: &str) -> Result<Element<'_>, String> {
    let inner = inner.trim();
    let name_end = inner.find(|c: char| c.is_ascii_whitespace()).unwrap_or(inner.len());
    Ok(Element { name: local(&inner[..name_end]), raw_attrs: &inner[name_end..], children: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_elements_and_text() {
        let x = r#"<?xml version="1.0"?><hp:p a="1" b='x &amp; y'><hp:t>A<hp:tab/>B &lt;C&gt; &#xAC00;</hp:t><!-- c --></hp:p>"#;
        let root = parse(x).unwrap();
        assert_eq!(root.name, "p");
        assert_eq!(root.attr("a"), Some("1"));
        assert_eq!(root.attr_text("b").as_deref(), Some("x & y"));
        assert_eq!(root.attr("missing"), None);
        let t = root.child("t").unwrap();
        assert_eq!(t.text(), "AB <C> 가");
        assert!(t.child("tab").is_some());
    }

    #[test]
    fn skips_named_elements() {
        let x = r#"<a><hp:linesegarray><hp:lineseg x="1"/></hp:linesegarray><b/><hp:linesegarray/></a>"#;
        let root = parse_skipping(x, &["linesegarray"]).unwrap();
        assert_eq!(root.elements().map(|e| e.name).collect::<Vec<_>>(), vec!["b"]);
    }

    #[test]
    fn rejects_mismatched_tags() {
        assert!(parse("<a><b></a></b>").is_err());
    }
}
