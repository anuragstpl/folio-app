//! EPUB 2 and 3: metadata, reading order, table of contents, chapters and images.

use crate::html::{clean_chapter, Refs};
use crate::{BookData, Chapter, TocEntry};
use std::collections::HashMap;
use std::io::{Cursor, Read};

#[derive(Debug)]
pub enum EpubError {
    NotZip,
    NoPackage,
    BadPackage(String),
    Empty,
}

impl std::fmt::Display for EpubError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EpubError::NotZip => write!(f, "This file is not an EPUB book (it is not a ZIP archive)."),
            EpubError::NoPackage => write!(f, "This EPUB has no package file, so it can't be opened."),
            EpubError::BadPackage(e) => write!(f, "This EPUB's package file is damaged ({e})."),
            EpubError::Empty => write!(f, "This EPUB has no readable chapters."),
        }
    }
}

impl std::error::Error for EpubError {}

/// Percent-decodes a URL path ("my%20book.xhtml" -> "my book.xhtml").
fn pct(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Joins a reference onto a base folder inside the archive, resolving "." and "..".
pub fn join(base_dir: &str, reference: &str) -> String {
    let reference = pct(reference.split(['#', '?']).next().unwrap_or(""));
    let mut parts: Vec<&str> = if reference.starts_with('/') {
        Vec::new()
    } else {
        base_dir.split('/').filter(|p| !p.is_empty()).collect()
    };
    for p in reference.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            x => parts.push(x),
        }
    }
    parts.join("/")
}

fn dir_of(path: &str) -> &str {
    path.rfind('/').map(|i| &path[..i]).unwrap_or("")
}

struct Archive {
    zip: zip::ZipArchive<Cursor<Vec<u8>>>,
    names: HashMap<String, String>, // lowercase -> real name, for sloppy case in hrefs
}

impl Archive {
    fn read(&mut self, path: &str) -> Option<Vec<u8>> {
        let real = if self.zip.index_for_name(path).is_some() {
            path.to_string()
        } else {
            self.names.get(&path.to_lowercase())?.clone()
        };
        let mut f = self.zip.by_name(&real).ok()?;
        if f.size() > 64 * 1024 * 1024 {
            return None;
        }
        let mut v = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut v).ok()?;
        Some(v)
    }
    fn text(&mut self, path: &str) -> Option<String> {
        let b = self.read(path)?;
        Some(decode_text(&b))
    }
}

/// UTF-8 (with or without BOM) or UTF-16; anything else is read as Windows-1252.
pub fn decode_text(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if b.len() >= 2 && (b[..2] == [0xFF, 0xFE] || b[..2] == [0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let units: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&c| cp1252(c)).collect(),
    }
}

fn cp1252(c: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    if (0x80..0xA0).contains(&c) {
        HIGH[(c - 0x80) as usize]
    } else {
        c as char
    }
}

fn local<'a>(n: &roxmltree::Node<'a, '_>) -> &'a str {
    n.tag_name().name()
}

/// Parses XML leniently: HTML entities that XML doesn't know (&nbsp; etc.) are replaced first.
fn parse_xml(text: &str) -> Result<roxmltree::Document<'_>, roxmltree::Error> {
    roxmltree::Document::parse_with_options(text, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() })
}

fn xml_safe(text: &str) -> String {
    text.replace("&nbsp;", "&#160;")
        .replace("&mdash;", "&#8212;")
        .replace("&ndash;", "&#8211;")
        .replace("&hellip;", "&#8230;")
        .replace("&rsquo;", "&#8217;")
        .replace("&lsquo;", "&#8216;")
        .replace("&rdquo;", "&#8221;")
        .replace("&ldquo;", "&#8220;")
        .replace("&copy;", "&#169;")
}

struct Item {
    href: String, // full path in the archive
    media: String,
    props: String,
}

/// Reads an EPUB. `on_image(n, path, bytes)` is called for every image so the caller can
/// store it; chapters refer to images as "img/<n>.<ext>".
pub fn read_epub(bytes: Vec<u8>, mut on_image: impl FnMut(&str, &[u8])) -> Result<BookData, EpubError> {
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| EpubError::NotZip)?;
    let names = zip.file_names().map(|n| (n.to_lowercase(), n.to_string())).collect();
    let mut ar = Archive { zip, names };

    // container.xml -> package document
    let opf_path = ar
        .text("META-INF/container.xml")
        .and_then(|c| {
            let doc = parse_xml(&c).ok()?;
            let r = doc.descendants().find(|n| local(n) == "rootfile")?;
            r.attribute("full-path").map(|s| s.to_string())
        })
        .or_else(|| {
            let names: Vec<String> = ar.zip.file_names().map(|s| s.to_string()).collect();
            names.into_iter().find(|n| n.to_lowercase().ends_with(".opf"))
        })
        .ok_or(EpubError::NoPackage)?;
    let opf_text = ar.text(&opf_path).ok_or(EpubError::NoPackage)?;
    let opf_text = xml_safe(&opf_text);
    let opf = parse_xml(&opf_text).map_err(|e| EpubError::BadPackage(e.to_string()))?;
    let base = dir_of(&opf_path).to_string();

    // Metadata.
    let meta_text = |name: &str| {
        opf.descendants()
            .find(|n| local(n) == name && n.tag_name().namespace().is_some_and(|ns| ns.contains("purl.org/dc")))
            .and_then(|n| n.text())
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|t| !t.is_empty())
    };
    let title = meta_text("title");
    let author = opf
        .descendants()
        .filter(|n| local(n) == "creator")
        .filter_map(|n| n.text())
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty())
        .take(2)
        .collect::<Vec<_>>()
        .join(", ");
    let language = meta_text("language").unwrap_or_default();

    // Manifest and spine.
    let mut items: HashMap<String, Item> = HashMap::new();
    for n in opf.descendants().filter(|n| local(n) == "item") {
        if let (Some(id), Some(href)) = (n.attribute("id"), n.attribute("href")) {
            items.insert(
                id.to_string(),
                Item {
                    href: join(&base, href),
                    media: n.attribute("media-type").unwrap_or("").to_string(),
                    props: n.attribute("properties").unwrap_or("").to_string(),
                },
            );
        }
    }
    let spine_node = opf.descendants().find(|n| local(n) == "spine");
    let ncx_id = spine_node.and_then(|s| s.attribute("toc")).map(|s| s.to_string());
    let mut spine: Vec<String> = Vec::new();
    if let Some(s) = spine_node {
        for r in s.children().filter(|n| local(n) == "itemref") {
            if let Some(it) = r.attribute("idref").and_then(|id| items.get(id)) {
                let m = it.media.as_str();
                if m.contains("html") || m.contains("xml") || it.href.ends_with(".xhtml") || it.href.ends_with(".html") {
                    spine.push(it.href.clone());
                }
            }
        }
    }
    if spine.is_empty() {
        return Err(EpubError::Empty);
    }

    // Cover image: EPUB 3 property, or EPUB 2 <meta name="cover">.
    let cover_id = opf
        .descendants()
        .find(|n| local(n) == "meta" && n.attribute("name") == Some("cover"))
        .and_then(|n| n.attribute("content"))
        .map(|s| s.to_string());
    let cover_href = items
        .values()
        .find(|i| i.props.split_whitespace().any(|p| p == "cover-image"))
        .map(|i| i.href.clone())
        .or_else(|| cover_id.and_then(|id| items.get(&id)).map(|i| i.href.clone()));

    // Images.
    let mut images: HashMap<String, String> = HashMap::new();
    let mut image_items: Vec<&Item> = items.values().filter(|i| i.media.starts_with("image/")).collect();
    image_items.sort_by(|a, b| a.href.cmp(&b.href));
    let mut cover = None;
    for (n, it) in image_items.iter().enumerate() {
        let ext = match it.media.as_str() {
            "image/png" => "png",
            "image/gif" => "gif",
            "image/svg+xml" => continue, // SVG could carry script: skip
            "image/webp" => "webp",
            _ => "jpg",
        };
        if let Some(b) = ar.read(&it.href) {
            let name = format!("img/{n}.{ext}");
            on_image(&name, &b);
            if cover_href.as_deref() == Some(it.href.as_str()) {
                cover = Some(name.clone());
            }
            images.insert(it.href.clone(), name);
        }
    }

    // Chapters.
    let chapter_index: HashMap<String, usize> = spine.iter().enumerate().map(|(i, h)| (h.clone(), i)).collect();
    let images = std::sync::Arc::new(images);
    let shared_index = std::sync::Arc::new(chapter_index.clone());
    let mut chapters = Vec::with_capacity(spine.len());
    for href in &spine {
        let src = ar.text(href).unwrap_or_default();
        let refs = Refs { base_dir: dir_of(href).to_string(), images: images.clone(), chapters: shared_index.clone() };
        let html = clean_chapter(&src, &refs);
        let text = crate::html::text_of(&html);
        let heading = first_heading(&html);
        chapters.push(Chapter { title: heading.unwrap_or_default(), chars: text.chars().count(), html, text });
    }

    // Table of contents: EPUB 3 nav document, else the EPUB 2 NCX.
    let mut toc: Vec<TocEntry> = Vec::new();
    let nav_href = items.values().find(|i| i.props.split_whitespace().any(|p| p == "nav")).map(|i| i.href.clone());
    if let Some(h) = nav_href {
        if let Some(t) = ar.text(&h) {
            let t = xml_safe(&t);
            if let Ok(doc) = parse_xml(&t) {
                let nav = doc
                    .descendants()
                    .filter(|n| local(n) == "nav")
                    .find(|n| n.attributes().any(|a| a.name() == "type" && a.value().contains("toc")))
                    .or_else(|| doc.descendants().find(|n| local(n) == "nav"));
                if let Some(nav) = nav {
                    let dir = dir_of(&h).to_string();
                    for a in nav.descendants().filter(|n| local(n) == "a") {
                        let depth = a.ancestors().filter(|n| local(n) == "ol" || local(n) == "ul").count().max(1) - 1;
                        let label: String = a.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect::<String>();
                        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
                        if let (Some(href), false) = (a.attribute("href"), label.is_empty()) {
                            if let Some(&ch) = chapter_index.get(&join(&dir, href)) {
                                toc.push(TocEntry { title: label, chapter: ch, depth });
                            }
                        }
                    }
                }
            }
        }
    }
    if toc.is_empty() {
        let ncx = ncx_id
            .and_then(|id| items.get(&id))
            .or_else(|| items.values().find(|i| i.media == "application/x-dtbncx+xml"))
            .map(|i| i.href.clone());
        if let Some(h) = ncx {
            if let Some(t) = ar.text(&h) {
                let t = xml_safe(&t);
                if let Ok(doc) = parse_xml(&t) {
                    let dir = dir_of(&h).to_string();
                    for p in doc.descendants().filter(|n| local(n) == "navPoint") {
                        let depth = p.ancestors().filter(|n| local(n) == "navPoint").count() - 1;
                        let label = p
                            .children()
                            .find(|n| local(n) == "navLabel")
                            .and_then(|l| l.descendants().find(|n| local(n) == "text"))
                            .and_then(|t| t.text())
                            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
                            .unwrap_or_default();
                        let src = p.children().find(|n| local(n) == "content").and_then(|c| c.attribute("src"));
                        if let (Some(src), false) = (src, label.is_empty()) {
                            if let Some(&ch) = chapter_index.get(&join(&dir, src)) {
                                toc.push(TocEntry { title: label, chapter: ch, depth });
                            }
                        }
                    }
                }
            }
        }
    }
    // Chapter titles from the TOC where the chapter itself has no heading.
    for e in &toc {
        if let Some(c) = chapters.get_mut(e.chapter) {
            if c.title.is_empty() || e.depth == 0 {
                if c.title.is_empty() || c.title.len() > e.title.len() + 40 {
                    c.title = e.title.clone();
                }
            }
        }
    }

    Ok(BookData {
        title: title.unwrap_or_default(),
        author,
        language,
        chapters,
        toc,
        cover,
    })
}

fn first_heading(html: &str) -> Option<String> {
    for tag in ["h1", "h2", "h3"] {
        if let Some(i) = html.find(&format!("<{tag}")) {
            let rest = &html[i..];
            let end = rest.find(&format!("</{tag}>"))?;
            let t = crate::html::text_of(&rest[..end]);
            let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
            if !t.is_empty() && t.chars().count() <= 120 {
                return Some(t);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_paths() {
        assert_eq!(join("OEBPS/text", "../images/a%20b.png"), "OEBPS/images/a b.png");
        assert_eq!(join("OEBPS", "ch1.xhtml#frag"), "OEBPS/ch1.xhtml");
        assert_eq!(join("", "/root.xhtml"), "root.xhtml");
    }

    #[test]
    fn decodes_text() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFhi"), "hi");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'h', 0, b'i', 0]), "hi");
        assert_eq!(decode_text(b"caf\xe9 \x93q\x94"), "café “q”");
    }
}
