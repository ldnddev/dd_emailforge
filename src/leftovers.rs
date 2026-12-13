//! Leftover starter copy found at export time.
//!
//! These notes do not fail validation or export. Merge tags are left alone.

use std::path::Path;

use serde_json::{Map, Value};

use crate::model::Template;

const TOKENS: [&str; 3] = ["example.com", "dummyimage.com", "Example Co"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StarterHit {
    pub token: &'static str,
    pub block: String,
}

pub fn starter_leftovers(template: &Template) -> Vec<StarterHit> {
    let value = serde_json::to_value(template).unwrap_or(Value::Null);
    let mut hits = Vec::new();
    walk(&value, "Template", &mut hits);
    hits
}

pub fn format_starter_leftovers(template: &Template) -> String {
    let hits = starter_leftovers(template);
    if hits.is_empty() {
        return String::new();
    }
    let mut parts = Vec::new();
    for token in TOKENS {
        let blocks: Vec<&str> = hits
            .iter()
            .filter(|hit| hit.token == token)
            .map(|hit| hit.block.as_str())
            .collect();
        if blocks.is_empty() {
            continue;
        }
        parts.push(format!("{token} in {}", blocks.join(", ")));
    }
    format!("Still using starter values: {}.", parts.join("; "))
}

pub fn export_summary(html_path: &Path, html_bytes: u64, leftovers: &str) -> String {
    let folder = html_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| ".".to_string());
    let file = html_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "template.html".to_string());
    let mut message = format!("Exported {folder} ({file}, {html_bytes} bytes).");
    if !leftovers.is_empty() {
        message.push(' ');
        message.push_str(leftovers);
    }
    message
}

fn walk(value: &Value, block: &str, hits: &mut Vec<StarterHit>) {
    match value {
        Value::Object(map) => {
            let block = match map.get("type").and_then(Value::as_str) {
                Some(kind) => block_label(kind, map),
                None => block.to_string(),
            };
            let typed = map.get("type").is_some();
            for (key, child) in map {
                if key == "type" {
                    continue;
                }
                let next = if typed {
                    block.clone()
                } else {
                    match key.as_str() {
                        "name" | "subject" | "preheader" | "base_url" | "lang" | "dir" | "head" => {
                            "Head".to_string()
                        }
                        "brand" => "Brand".to_string(),
                        _ => block.clone(),
                    }
                };
                walk(child, &next, hits);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk(item, block, hits);
            }
        }
        Value::String(text) => record(text, block, hits),
        _ => {}
    }
}

fn block_label(kind: &str, map: &Map<String, Value>) -> String {
    let excerpt = match kind {
        "email-article" => first_text(map, &["title", "copy"]),
        "email-hero" => first_text(map, &["heading", "subheading"]),
        "email-cta" => first_text(map, &["button_label", "heading"]),
        "email-header" => first_text(map, &["logo_alt"]),
        "email-footer" => first_text(map, &["company_name"]),
        "mj-text" | "mj-button" | "mj-navbar-link" | "mj-table" => first_text(map, &["content"]),
        "mj-image" | "mj-carousel-image" => first_text(map, &["alt", "title"]),
        "mj-accordion-element" => first_text(map, &["title"]),
        "mj-section" | "mj-wrapper" => first_text(map, &["label"]),
        _ => None,
    };
    match excerpt.and_then(clip_excerpt) {
        Some(text) => format!("{kind} {text}"),
        None => kind.to_string(),
    }
}

fn first_text<'a>(map: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        map.get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    })
}

fn clip_excerpt(raw: &str) -> Option<String> {
    let flat = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.is_empty() {
        return None;
    }
    if flat.chars().count() <= 40 {
        return Some(flat);
    }
    let mut out: String = flat.chars().take(39).collect();
    out.push('…');
    Some(out)
}

fn record(text: &str, block: &str, hits: &mut Vec<StarterHit>) {
    for token in TOKENS {
        if !contains_outside_merge(text, token) {
            continue;
        }
        if hits
            .iter()
            .any(|hit| hit.token == token && hit.block == block)
        {
            continue;
        }
        hits.push(StarterHit {
            token,
            block: block.to_string(),
        });
    }
}

fn contains_outside_merge(text: &str, token: &str) -> bool {
    let mask = merge_mask(text);
    let bytes = text.as_bytes();
    let needle = token.as_bytes();
    if needle.is_empty() || needle.len() > bytes.len() {
        return false;
    }
    bytes
        .windows(needle.len())
        .enumerate()
        .any(|(index, window)| {
            window == needle && mask[index..index + needle.len()].iter().all(|bit| !bit)
        })
}

fn merge_mask(text: &str) -> Vec<bool> {
    let bytes = text.as_bytes();
    let mut mask = vec![false; bytes.len()];
    let mut index = 0;
    while index < bytes.len() {
        let Some((open, close)) = merge_pair(&bytes[index..]) else {
            index += 1;
            continue;
        };
        let search_from = index + open.len();
        let Some(relative) = bytes[search_from..]
            .windows(close.len())
            .position(|window| window == close)
        else {
            index += 1;
            continue;
        };
        let end = search_from + relative + close.len();
        mask[index..end].fill(true);
        index = end;
    }
    mask
}

fn merge_pair(rest: &[u8]) -> Option<(&'static [u8], &'static [u8])> {
    if rest.starts_with(b"{{") {
        Some((b"{{", b"}}"))
    } else if rest.starts_with(b"[[") {
        Some((b"[[", b"]]"))
    } else if rest.starts_with(b"*|") {
        Some((b"*|", b"|*"))
    } else if rest.starts_with(b"{%") {
        Some((b"{%", b"%}"))
    } else if rest.starts_with(b"<%") {
        Some((b"<%", b"%>"))
    } else if rest.starts_with(b"%%") {
        Some((b"%%", b"%%"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starters::StarterKind;

    #[test]
    fn newsletter_names_the_blocks_that_still_use_starter_copy() {
        let template = Template::starter(StarterKind::Newsletter, "Digest");
        let note = format_starter_leftovers(&template);
        assert!(note.contains("example.com"), "{note}");
        assert!(note.contains("dummyimage.com"), "{note}");
        assert!(note.contains("Example Co"), "{note}");
        assert!(note.contains("Story one"), "{note}");
        assert!(note.contains("Story two"), "{note}");
        assert!(!note.contains("UNSUB"), "{note}");
        assert!(note.starts_with("Still using starter values:"), "{note}");
    }

    #[test]
    fn merge_tags_are_not_starter_leftovers() {
        let mut template = Template::minimal();
        template.subject = "{{ example.com }}".into();
        template.preheader = "[[example.com]]".into();
        template.base_url = "*|example.com|*".into();
        template.head.title = "{% example.com %}".into();
        template.head.css = "%%example.com%%".into();
        template.head.json_ld = "<% example.com %>".into();
        template.brand.font_family = "{{ example.com }}".into();
        template.name = "See https://example.com and {{ example.com }}".into();
        let hits = starter_leftovers(&template);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].token, "example.com");
        assert_eq!(hits[0].block, "Head");
        let note = format_starter_leftovers(&template);
        assert_eq!(note.matches("example.com").count(), 1, "{note}");
        assert!(note.contains("Head"), "{note}");
        assert!(!note.contains("Brand"), "{note}");
        assert!(!note.contains("dummyimage.com"), "{note}");
        assert!(!note.contains("Example Co"), "{note}");
        assert!(contains_outside_merge(
            "https://cdn.example.com/logo.png",
            "example.com"
        ));
        assert!(!contains_outside_merge("*|UNSUB|*", "UNSUB"));
    }

    #[test]
    fn example_co_match_is_case_sensitive() {
        let mut template = Template::minimal();
        template.name = "example co".into();
        assert!(format_starter_leftovers(&template).is_empty());
        template.name = "Example Co".into();
        let note = format_starter_leftovers(&template);
        assert!(note.contains("Example Co"), "{note}");
    }

    #[test]
    fn summary_names_the_folder_and_the_html_size() {
        let message = export_summary(Path::new("/tmp/out/template.html"), 128, "");
        assert_eq!(message, "Exported /tmp/out (template.html, 128 bytes).");
        let with_note = export_summary(
            Path::new("template.html"),
            12,
            "Still using starter values: example.com in Head.",
        );
        assert_eq!(
            with_note,
            "Exported . (template.html, 12 bytes). Still using starter values: example.com in Head."
        );
    }
}
