//! Reading a recipe from a web page: the page's text is pulled out of its
//! HTML, then read like a recipe pasted as text (see `text_import`).
//! Fetching the page is the app's job; nothing here touches the network.

use crate::text_import::{self, Imported};

/// A recipe read from a page, and the name the page gives it.
pub struct FromPage {
    pub name: String,
    pub imported: Imported,
}

/// Reads the recipe on a page from its HTML.
pub fn read(html: &str) -> FromPage {
    let name = heading(html).unwrap_or_else(|| "Recipe from a link".into());
    // Only the article, when the page marks one: menus and comments hold
    // words ("Classic Chrome recipes") that would confuse the reader.
    let body = section(html, "article").or_else(|| section(html, "main")).unwrap_or(html);
    FromPage { name, imported: text_import::parse(&text_of(body)) }
}

/// The part of `html` inside the first `<tag …>…</tag>`.
fn section<'a>(html: &'a str, tag: &str) -> Option<&'a str> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find(&format!("<{tag}"))?;
    let end = lower[start..].find(&format!("</{tag}>")).map(|e| start + e)?;
    Some(&html[start..end])
}

/// The page's main heading, or its title.
fn heading(html: &str) -> Option<String> {
    for tag in ["h1", "title"] {
        if let Some(inner) = section(html, tag) {
            let text = text_of(inner);
            let text = text.split(['|', '–', '—']).next().unwrap_or("").trim().to_string();
            if !text.is_empty() {
                return Some(text.chars().take(80).collect());
            }
        }
    }
    None
}

/// The text of some HTML, one line per paragraph, list item or line break.
pub fn text_of(html: &str) -> String {
    let mut out = String::new();
    let mut chars = html.char_indices().peekable();
    let lower = html.to_ascii_lowercase();
    let mut skip_until: Option<&str> = None;
    while let Some((i, c)) = chars.next() {
        if let Some(end) = skip_until {
            if lower[i..].starts_with(end) {
                skip_until = None;
            }
            continue;
        }
        if c == '<' {
            let rest = &lower[i..];
            if rest.starts_with("<script") {
                skip_until = Some("</script");
                continue;
            }
            if rest.starts_with("<style") {
                skip_until = Some("</style");
                continue;
            }
            let block = ["<br", "<p", "</p", "<li", "</li", "<div", "</div", "<h", "</h", "<tr", "</tr", "<td"];
            if block.iter().any(|b| rest.starts_with(b)) {
                out.push('\n');
            }
            // Skip to the end of the tag.
            for (_, c) in chars.by_ref() {
                if c == '>' {
                    break;
                }
            }
            continue;
        }
        out.push(c);
    }
    let decoded = decode_entities(&out);
    decoded.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|e| *e <= 10);
        let Some(end) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "minus" => Some('-'),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            e if e.starts_with("#x") || e.starts_with("#X") => u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32),
            e if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recipe_page_is_read() {
        let html = r#"<html><head><title>Kodachrome 64 | Some Blog</title><style>p{}</style></head>
            <body><nav>Classic Negative recipes</nav><article><h1>Kodachrome&nbsp;64</h1>
            <p>A lovely look.</p><p>Classic Chrome<br>Grain Effect: Weak, Small<br>
            White Balance: Daylight, +2 Red &amp; &#8722;5 Blue<br>Highlight: 0<br>Shadow: +0.5</p>
            <script>var x = "Velvia";</script></article></body></html>"#;
        let page = read(html);
        assert_eq!(page.name, "Kodachrome 64");
        let s = &page.imported.settings;
        assert_eq!(s.film_simulation, Some(0x0B));
        assert_eq!((s.wb_shift_red, s.wb_shift_blue), (Some(2), Some(-5)));
        assert_eq!(s.shadow, Some(5));
    }

    #[test]
    fn entities_and_tags_become_plain_lines() {
        assert_eq!(text_of("a&amp;b<br/>c &#x41; &bogus; x"), "a&b\nc A &bogus; x");
    }
}
