// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Document strings that end up in CSS or in a link target. Everything in a
//! document is untrusted input, so none of it may change the output's structure.

use std::fmt::Write;

/// Escape text for a single-quoted CSS string inside a `<style>` element.
/// `<` must not survive: the HTML parser looks for `</style>` before any CSS
/// is read, so quoting alone does not contain it. A raw line break would end
/// the string.
pub(crate) fn escape_css(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '<' | '>' | '"' => {
                let _ = write!(out, "\\{:x} ", c as u32);
            }
            // NUL has no valid CSS escape.
            '\0' => {}
            c if c.is_control() => {
                let _ = write!(out, "\\{:x} ", c as u32);
            }
            _ => out.push(c),
        }
    }
    out
}

/// The link target if it is safe to click, without control characters.
/// Web, mail, phone and FTP addresses pass, and so do addresses without a
/// scheme. Anything else (`javascript:`, `data:`, `vbscript:`, `file:`) is
/// `None`, and the caller keeps the link's text only.
pub(crate) fn safe_url(url: &str) -> Option<String> {
    // Browsers ignore line breaks and tabs inside a URL and control characters
    // around it, so "java\nscript:" has to be judged without them.
    let url: String = url.chars().filter(|c| !c.is_control()).collect();
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    let head = &url[..url.find(['/', '?', '#']).unwrap_or(url.len())];
    let ok = match head.split_once(':') {
        Some((scheme, _)) => ["http", "https", "mailto", "tel", "ftp"]
            .iter()
            .any(|s| scheme.eq_ignore_ascii_case(s)),
        // Markdown decodes entities in a target: "javascript&#58;" has a scheme.
        None => !url[..url.find(['/', '?']).unwrap_or(url.len())].contains('&'),
    };
    ok.then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_strings_stay_closed() {
        assert_eq!(escape_css("맑은 고딕"), "맑은 고딕");
        assert_eq!(escape_css("a'b\\c"), "a\\'b\\\\c");
        assert_eq!(escape_css("</style>"), "\\3c /style\\3e ");
        assert_eq!(escape_css("a\nb\0"), "a\\a b");
    }

    #[test]
    fn ordinary_links_pass() {
        for u in [
            "https://example.com/a?b=1&c=2#d",
            "HTTP://example.com",
            "mailto:a@example.com",
            "tel:+8225551234",
            "www.example.com",
            "page.html?t=10:30",
            "#bookmark",
        ] {
            assert_eq!(safe_url(u).as_deref(), Some(u));
        }
        assert_eq!(safe_url("  https://example.com\n").as_deref(), Some("https://example.com"));
    }

    #[test]
    fn script_links_are_dropped() {
        for u in [
            "",
            "javascript:alert(1)",
            " JavaScript:alert(1)",
            "java\nscript:alert(1)",
            "\u{1}javascript:alert(1)",
            "javascript&#58;alert(1)",
            "javascript&colon;alert(1)",
            "javascript\\:alert(1)",
            "data:text/html,x",
            "vbscript:x",
            "file:///C:/x",
        ] {
            assert_eq!(safe_url(u), None, "{u:?}");
        }
    }
}
