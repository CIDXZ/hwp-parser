// Copyright (c) 2026 Boddeti Rahul Naidu
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::io::Write;

const USAGE: &str = "Usage: hwp2html <input.hwp|input.hwpx> [output] [--format html|md|txt] [--embed-images]

Converts an HWP (.hwp) or HWPX (.hwpx) document to HTML, Markdown or plain text.
The format comes from --format, or else from the output file's extension
(.md, .txt, anything else is HTML). With no output file, writes to stdout.";

fn main() {
    let mut positional = Vec::new();
    let mut format: Option<String> = None;
    let mut embed_images = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{}", USAGE);
                return;
            }
            "-f" | "--format" => format = args.next(),
            "--embed-images" => embed_images = true,
            _ => positional.push(a),
        }
    }
    let Some(input) = positional.first() else {
        eprintln!("{}", USAGE);
        std::process::exit(2);
    };
    let output = positional.get(1);

    let format = format.unwrap_or_else(|| match output.map(|o| o.to_lowercase()) {
        Some(o) if o.ends_with(".md") || o.ends_with(".markdown") => "md".into(),
        Some(o) if o.ends_with(".txt") => "txt".into(),
        _ => "html".into(),
    });

    let data = match std::fs::read(input) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Cannot read {}: {}", input, e);
            std::process::exit(1);
        }
    };
    let result = match format.as_str() {
        "md" | "markdown" => hwp_parser::hwp_to_markdown(&data, hwp_parser::MarkdownOptions { embed_images }),
        "txt" | "text" => hwp_parser::hwp_to_text(&data),
        "html" => hwp_parser::hwp_to_html(&data),
        other => {
            eprintln!("Unknown format: {} (use html, md or txt)", other);
            std::process::exit(2);
        }
    };
    let out = match result {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}: {}", input, e);
            std::process::exit(1);
        }
    };
    match output {
        Some(path) => {
            if let Err(e) = std::fs::write(path, &out) {
                eprintln!("Cannot write {}: {}", path, e);
                std::process::exit(1);
            }
        }
        None => {
            let _ = std::io::stdout().write_all(out.as_bytes());
        }
    }
}
