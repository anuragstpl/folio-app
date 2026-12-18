//! Book HTML made safe and simple: no scripts, styles or remote content, only the tags a
//! reader needs. Images point at files the app extracted; links to other chapters become
//! `#ch-N` so the reader can follow them without navigating the app away.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// How to rewrite a chapter's image and link references.
pub struct Refs {
    /// Folder of the chapter file inside the book; references are relative to it.
    pub base_dir: String,
    /// Book path of an image -> its extracted file name (e.g. "img/3.jpg").
    pub images: Arc<HashMap<String, String>>,
    /// Book path of a spine document -> chapter index.
    pub chapters: Arc<HashMap<String, usize>>,
}

const TAGS: &[&str] = &[
    "p", "div", "section", "article", "aside", "header", "footer", "main", "nav", "center", "h1", "h2", "h3",
    "h4", "h5", "h6", "span", "em", "i", "strong", "b", "u", "s", "small", "big", "sub", "sup", "mark", "blockquote",
    "q", "cite", "abbr", "dfn", "br", "hr", "ul", "ol", "li", "dl", "dt", "dd", "figure", "figcaption", "img", "a",
    "pre", "code", "kbd", "samp", "var", "table", "caption", "thead", "tbody", "tfoot", "tr", "th", "td", "ruby",
    "rt", "rp", "time", "wbr",
];

/// Sanitises one chapter (a whole XHTML document or a fragment).
pub fn clean_chapter(source: &str, refs: &Refs) -> String {
    let tags: HashSet<&str> = TAGS.iter().copied().collect();
    let mut b = ammonia::Builder::default();
    b.tags(tags)
        .clean_content_tags(["script", "style", "title", "head", "noscript", "template", "svg", "math"].into())
        .generic_attributes(["id", "lang", "dir"].into())
        .tag_attributes(
            [
                ("img", ["src", "alt", "width", "height"].into()),
                ("a", ["href"].into()),
                ("td", ["colspan", "rowspan"].into()),
                ("th", ["colspan", "rowspan"].into()),
                ("ol", ["start", "type"].into()),
            ]
            .into(),
        )
        .url_schemes(["http", "https", "mailto"].into())
        .url_relative(ammonia::UrlRelative::PassThrough)
        .link_rel(Some("noopener"))
        .strip_comments(true);
    let base = refs.base_dir.clone();
    let resolve = move |r: &str| crate::epub::join(&base, r);
    let images = refs.images.clone();
    let chapters = refs.chapters.clone();
    b.attribute_filter(move |element, attribute, value| match (element, attribute) {
        ("img", "src") => {
            let path = resolve(value);
            images.get(&path).map(|f| f.clone().into())
        }
        ("img", "width") | ("img", "height") => None, // let the reader size images
        ("a", "href") => {
            let v = value.trim();
            if v.starts_with("http://") || v.starts_with("https://") || v.starts_with("mailto:") {
                return Some(v.to_string().into());
            }
            let (file, frag) = v.split_once('#').unwrap_or((v, ""));
            if file.is_empty() {
                return if frag.is_empty() { None } else { Some(format!("#{frag}").into()) };
            }
            let path = resolve(file);
            chapters.get(&path).map(|n| {
                if frag.is_empty() {
                    format!("#ch-{n}").into()
                } else {
                    format!("#ch-{n}:{frag}").into()
                }
            })
        }
        _ => Some(value.into()),
    });
    let out = b.clean(source).to_string();
    tidy_whitespace(&out)
}

/// Collapses the blank runs that sanitising leaves behind.
fn tidy_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank = 0;
    for line in s.lines() {
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out.trim().to_string()
}

fn decode_entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "mdash" => '—',
        "ndash" => '–',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        _ => {
            let n = name.strip_prefix('#')?;
            let code = if let Some(h) = n.strip_prefix('x').or_else(|| n.strip_prefix('X')) {
                u32::from_str_radix(h, 16).ok()?
            } else {
                n.parse().ok()?
            };
            char::from_u32(code)?
        }
    })
}

const BLOCKS: &[&str] = &[
    "p", "div", "section", "article", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "br", "hr", "tr",
    "dt", "dd", "figcaption", "pre", "table", "header", "footer", "aside",
];

/// Plain text of (sanitised) HTML, one paragraph per line.
pub fn text_of(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut chars = html.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '<' => {
                let end = html[i..].find('>').map(|e| i + e).unwrap_or(html.len() - 1);
                let tag = html[i + 1..end].trim_start_matches('/');
                let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                if BLOCKS.contains(&name.to_ascii_lowercase().as_str()) && !out.ends_with('\n') {
                    out.push('\n');
                }
                while let Some(&(j, _)) = chars.peek() {
                    if j > end {
                        break;
                    }
                    chars.next();
                }
            }
            '&' => {
                let rest = &html[i + 1..];
                if let Some(semi) = rest.find(';').filter(|&s| s <= 10) {
                    if let Some(ch) = decode_entity(&rest[..semi]) {
                        out.push(ch);
                        for _ in 0..=semi {
                            chars.next();
                        }
                        continue;
                    }
                }
                out.push('&');
            }
            '\n' | '\r' | '\t' => {
                if !out.ends_with(' ') && !out.ends_with('\n') {
                    out.push(' ');
                }
            }
            ' ' => {
                if !out.ends_with(' ') && !out.ends_with('\n') {
                    out.push(' ');
                }
            }
            _ => out.push(c),
        }
    }
    out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_and_rewrites() {
        let mut images = HashMap::new();
        images.insert("OEBPS/images/map.png".to_string(), "img/0.png".to_string());
        let mut chapters = HashMap::new();
        chapters.insert("OEBPS/text/ch2.xhtml".to_string(), 1usize);
        let refs = Refs { base_dir: "OEBPS/text".into(), images: Arc::new(images), chapters: Arc::new(chapters) };
        let src = r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>One</title>
            <style>p{color:red}</style><script>alert(1)</script></head><body>
            <h1 class="x" style="color:red">Chapter One</h1>
            <p onclick="evil()">Hello <em>world</em> &amp; friends.</p>
            <img src="../images/map.png" width="900" alt="Map"/>
            <a href="ch2.xhtml#s1">next</a> <a href="https://example.com">site</a> <a href="javascript:x()">bad</a>
            <iframe src="https://evil"></iframe></body></html>"#;
        let out = clean_chapter(src, &refs);
        assert!(!out.contains("script") && !out.contains("alert") && !out.contains("style") && !out.contains("onclick"));
        assert!(!out.contains("<title>") && !out.contains(">One<"));
        assert!(out.contains("<h1>Chapter One</h1>"), "{out}");
        assert!(out.contains(r#"<img src="img/0.png" alt="Map">"#), "{out}");
        assert!(out.contains(r##"href="#ch-1:s1""##), "{out}");
        assert!(out.contains(r#"href="https://example.com""#));
        assert!(!out.contains("javascript") && !out.contains("iframe"));
        let text = text_of(&out);
        assert_eq!(text.lines().next(), Some("Chapter One"));
        assert!(text.contains("Hello world & friends."));
    }

    #[test]
    fn entities_and_blocks() {
        assert_eq!(text_of("<p>A&nbsp;B&#8212;C&#x2019;s</p><p>Two</p>"), "A B—C’s\nTwo");
        assert_eq!(escape("<a & b>"), "&lt;a &amp; b&gt;");
    }
}
