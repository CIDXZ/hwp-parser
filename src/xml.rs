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

const MAX_DEPTH: usize = 512;

#[derive(Debug, Clone)]
pub enum Node {
    Element(Element),
    Text(String),
}

#[derive(Debug, Clone, Default)]
pub struct Element {
    /// Local name, without namespace prefix.
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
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

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    pub fn children_named<'s>(&'s self, name: &'s str) -> impl Iterator<Item = &'s Element> + 's {
        self.elements().filter(move |e| e.name == name)
    }

    /// First descendant (depth first) with this name.
    pub fn find(&self, name: &str) -> Option<&Element> {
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

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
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
    out
}

/// Parse a document and return its root element.
pub fn parse(src: &str) -> Result<Element, String> {
    let b = src.as_bytes();
    let n = b.len();
    let mut i = 0;
    // Stack of open elements; index 0 is a synthetic document node.
    let mut stack: Vec<Element> = vec![Element::default()];

    while i < n {
        if b[i] != b'<' {
            let start = i;
            while i < n && b[i] != b'<' {
                i += 1;
            }
            if stack.len() > 1 {
                let text = decode_entities(&src[start..i]);
                stack.last_mut().unwrap().children.push(Node::Text(text));
            }
            continue;
        }
        let rest = &src[i..];
        if rest.starts_with("<?") {
            i += rest.find("?>").map(|e| e + 2).ok_or("XML: unterminated processing instruction")?;
        } else if rest.starts_with("<!--") {
            i += rest.find("-->").map(|e| e + 3).ok_or("XML: unterminated comment")?;
        } else if rest.starts_with("<![CDATA[") {
            let e = rest.find("]]>").ok_or("XML: unterminated CDATA")?;
            if stack.len() > 1 {
                stack.last_mut().unwrap().children.push(Node::Text(rest[9..e].to_string()));
            }
            i += e + 3;
        } else if rest.starts_with("<!") {
            // DOCTYPE (possibly with an internal subset in brackets).
            let mut depth = 0i32;
            let mut j = 2;
            let rb = rest.as_bytes();
            while j < rb.len() {
                match rb[j] {
                    b'[' => depth += 1,
                    b']' => depth -= 1,
                    b'>' if depth <= 0 => break,
                    _ => {}
                }
                j += 1;
            }
            i += j + 1;
        } else if rest.starts_with("</") {
            let e = rest.find('>').ok_or("XML: unterminated end tag")?;
            let name = local(rest[2..e].trim());
            if stack.len() <= 1 {
                return Err("XML: unexpected end tag".into());
            }
            let el = stack.pop().unwrap();
            if el.name != name {
                return Err(format!("XML: mismatched end tag </{}> for <{}>", name, el.name));
            }
            stack.last_mut().unwrap().children.push(Node::Element(el));
            i += e + 1;
        } else {
            // Start tag: scan to the closing '>' outside quoted values.
            let rb = rest.as_bytes();
            let mut j = 1;
            let mut quote = 0u8;
            while j < rb.len() {
                let c = rb[j];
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
            if j >= rb.len() {
                return Err("XML: unterminated start tag".into());
            }
            let self_closing = rb[j - 1] == b'/';
            let inner = &rest[1..if self_closing { j - 1 } else { j }];
            let el = parse_tag(inner)?;
            i += j + 1;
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

fn parse_tag(inner: &str) -> Result<Element, String> {
    let inner = inner.trim();
    let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
    let mut el = Element { name: local(&inner[..name_end]).to_string(), ..Default::default() };
    let mut rest = inner[name_end..].trim_start();
    while !rest.is_empty() {
        let eq = match rest.find('=') {
            Some(e) => e,
            None => break,
        };
        let key = local(rest[..eq].trim()).to_string();
        let after = rest[eq + 1..].trim_start();
        let q = after.chars().next().ok_or("XML: attribute without value")?;
        if q != '"' && q != '\'' {
            return Err("XML: unquoted attribute value".into());
        }
        let close = after[1..].find(q).ok_or("XML: unterminated attribute value")?;
        let value = decode_entities(&after[1..1 + close]);
        // xmlns declarations are not useful once prefixes are dropped.
        if !rest[..eq].trim().starts_with("xmlns") {
            el.attrs.push((key, value));
        }
        rest = after[close + 2..].trim_start();
    }
    Ok(el)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_elements_and_text() {
        let x = r#"<?xml version="1.0"?><hp:p a="1" b='x &amp; y'><hp:t>A<hp:tab/>B &lt;C&gt; &#xAC00;</hp:t><!-- c --></hp:p>"#;
        let root = parse(x).unwrap();
        assert_eq!(root.name, "p");
        assert_eq!(root.attr("b"), Some("x & y"));
        let t = root.child("t").unwrap();
        assert_eq!(t.text(), "AB <C> 가");
        assert!(t.child("tab").is_some());
    }

    #[test]
    fn rejects_mismatched_tags() {
        assert!(parse("<a><b></a></b>").is_err());
    }
}
