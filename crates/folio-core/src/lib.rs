//! Folio core, shared by the Android and iOS apps:
//!
//! - [`epub`], [`txt`]: importing books into chapters of safe HTML
//! - [`html`]: the sanitiser and plain-text extraction
//! - [`Library`]: the saved list of books, reading positions and bookmarks
//! - [`search`]: finding text in a book

pub mod epub;
pub mod html;
pub mod txt;

use serde::{Deserialize, Serialize};
use std::path::Path;

/// A book as imported, before it is saved.
pub struct BookData {
    pub title: String,
    pub author: String,
    pub language: String,
    pub chapters: Vec<Chapter>,
    pub toc: Vec<TocEntry>,
    /// Extracted cover image, e.g. "img/0.jpg".
    pub cover: Option<String>,
}

pub struct Chapter {
    pub title: String,
    pub html: String,
    pub text: String,
    pub chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TocEntry {
    pub title: String,
    pub chapter: usize,
    pub depth: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterInfo {
    pub title: String,
    pub chars: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct Position {
    pub chapter: usize,
    /// How far through the chapter, 0..1.
    pub fraction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub id: String,
    pub chapter: usize,
    pub fraction: f64,
    pub snippet: String,
    pub created_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub id: String,
    pub title: String,
    pub author: String,
    #[serde(default)]
    pub language: String,
    pub format: String,
    pub added_ms: i64,
    #[serde(default)]
    pub opened_ms: i64,
    pub chapters: Vec<ChapterInfo>,
    #[serde(default)]
    pub toc: Vec<TocEntry>,
    /// Cover image relative to the book's folder, if the book has one.
    #[serde(default)]
    pub cover: Option<String>,
    /// Background and text colour for a drawn cover.
    pub colors: (String, String),
    #[serde(default)]
    pub position: Position,
    #[serde(default)]
    pub finished: bool,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    /// Content hash, to spot the same file imported twice.
    pub hash: String,
}

impl Book {
    pub fn total_chars(&self) -> usize {
        self.chapters.iter().map(|c| c.chars).sum::<usize>().max(1)
    }

    /// Reading progress through the whole book, 0..1, weighted by chapter length.
    pub fn progress(&self) -> f64 {
        let before: usize = self.chapters.iter().take(self.position.chapter).map(|c| c.chars).sum();
        let here = self.chapters.get(self.position.chapter).map(|c| c.chars).unwrap_or(0) as f64;
        ((before as f64 + here * self.position.fraction.clamp(0.0, 1.0)) / self.total_chars() as f64).clamp(0.0, 1.0)
    }

    /// Minutes left at about 1,000 characters (200 words) a minute.
    pub fn minutes_left(&self) -> u32 {
        let left = (1.0 - self.progress()) * self.total_chars() as f64;
        (left / 1000.0).ceil() as u32
    }
}

/// What the library screen needs for each book.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BookSummary {
    pub id: String,
    pub title: String,
    pub author: String,
    pub cover: Option<String>,
    pub colors: (String, String),
    pub progress: f64,
    pub minutes_left: u32,
    pub chapter_title: String,
    pub chapter_number: usize,
    pub finished: bool,
    pub opened_ms: i64,
    pub added_ms: i64,
}

impl Book {
    pub fn summary(&self) -> BookSummary {
        let ch = self.position.chapter.min(self.chapters.len().saturating_sub(1));
        BookSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            author: self.author.clone(),
            cover: self.cover.clone(),
            colors: self.colors.clone(),
            progress: self.progress(),
            minutes_left: self.minutes_left(),
            chapter_title: self.chapters.get(ch).map(|c| c.title.clone()).unwrap_or_default(),
            chapter_number: ch + 1,
            finished: self.finished,
            opened_ms: self.opened_ms,
            added_ms: self.added_ms,
        }
    }
}

/// Cover colours, picked from the title so a book always gets the same ones.
const PALETTE: [(&str, &str); 10] = [
    ("#1F3A5F", "#F3EBDD"),
    ("#E8D5B5", "#2A2218"),
    ("#C8553D", "#FFF4EC"),
    ("#2E6E5E", "#F1F7F4"),
    ("#3D3B4F", "#EDEBF7"),
    ("#F2C14E", "#2A2007"),
    ("#D9DEE7", "#1E2633"),
    ("#6B3E57", "#F8ECF2"),
    ("#4A6B2E", "#F2F7EC"),
    ("#A44A3F", "#FBEFE7"),
];

/// FNV-1a, enough to recognise the same file.
pub fn hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}{:x}", h, bytes.len())
}

pub fn colors_for(title: &str) -> (String, String) {
    let h = hash(title.as_bytes());
    let n = u64::from_str_radix(&h[..8], 16).unwrap_or(0) as usize % PALETTE.len();
    (PALETTE[n].0.to_string(), PALETTE[n].1.to_string())
}

impl BookData {
    /// Metadata for the library; chapter HTML and text are saved separately.
    pub fn into_book(&self, id: &str, format: &str, file_name: &str, hash: String, now_ms: i64) -> Book {
        let title = if self.title.trim().is_empty() {
            file_name.rsplit_once('.').map(|(s, _)| s).unwrap_or(file_name).replace(['_', '-'], " ")
        } else {
            self.title.trim().to_string()
        };
        Book {
            id: id.to_string(),
            colors: colors_for(&title),
            title,
            author: self.author.clone(),
            language: self.language.clone(),
            format: format.to_string(),
            added_ms: now_ms,
            opened_ms: 0,
            chapters: self.chapters.iter().map(|c| ChapterInfo { title: c.title.clone(), chars: c.chars }).collect(),
            toc: self.toc.clone(),
            cover: self.cover.clone(),
            position: Position::default(),
            finished: false,
            bookmarks: Vec::new(),
            hash,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Library {
    #[serde(default)]
    pub books: Vec<Book>,
}

impl Library {
    pub fn load(path: &Path) -> Library {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self).expect("library serialises"))?;
        std::fs::rename(tmp, path)
    }

    pub fn get(&self, id: &str) -> Option<&Book> {
        self.books.iter().find(|b| b.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Book> {
        self.books.iter_mut().find(|b| b.id == id)
    }

    pub fn by_hash(&self, hash: &str) -> Option<&Book> {
        self.books.iter().find(|b| b.hash == hash)
    }

    /// Most recently opened (or added) first.
    pub fn summaries(&self) -> Vec<BookSummary> {
        let mut v: Vec<BookSummary> = self.books.iter().map(|b| b.summary()).collect();
        v.sort_by(|a, b| b.opened_ms.max(b.added_ms).cmp(&a.opened_ms.max(a.added_ms)));
        v
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub chapter: usize,
    pub fraction: f64,
    pub before: String,
    pub matched: String,
    pub after: String,
}

/// Case-insensitive search through chapter texts. `texts[i]` is chapter i's plain text.
pub fn search(texts: &[String], query: &str, limit: usize) -> Vec<Hit> {
    let q: Vec<char> = query.trim().to_lowercase().chars().collect();
    if q.len() < 2 {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for (ci, text) in texts.iter().enumerate() {
        let chars: Vec<char> = text.chars().collect();
        let lower: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
        let mut i = 0;
        while i + q.len() <= lower.len() {
            if lower[i..i + q.len()] == q[..] {
                let s = i.saturating_sub(40);
                let e = (i + q.len() + 60).min(chars.len());
                let clean = |v: &[char]| v.iter().map(|&c| if c == '\n' { ' ' } else { c }).collect::<String>();
                hits.push(Hit {
                    chapter: ci,
                    fraction: i as f64 / chars.len().max(1) as f64,
                    before: clean(&chars[s..i]),
                    matched: chars[i..i + q.len()].iter().collect(),
                    after: clean(&chars[i + q.len()..e]),
                });
                if hits.len() >= limit {
                    return hits;
                }
                i += q.len();
            } else {
                i += 1;
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A small but complete EPUB 3 (with an EPUB 2 NCX too), built in memory.
    pub fn sample_epub() -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let stored: zip::write::SimpleFileOptions =
                zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            let deflated: zip::write::SimpleFileOptions =
                zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            z.start_file("mimetype", stored).unwrap();
            z.write_all(b"application/epub+zip").unwrap();
            z.start_file("META-INF/container.xml", deflated).unwrap();
            z.write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
            z.start_file("OEBPS/content.opf", deflated).unwrap();
            z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
 <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:identifier id="id">urn:uuid:1</dc:identifier>
  <dc:title>The Salt Road</dc:title>
  <dc:creator>J. Okafor</dc:creator>
  <dc:language>en</dc:language>
  <meta name="cover" content="cover"/>
 </metadata>
 <manifest>
  <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
  <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
  <item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  <item id="c2" href="text/ch%202.xhtml" media-type="application/xhtml+xml"/>
  <item id="cover" href="images/cover.jpg" media-type="image/jpeg"/>
  <item id="evil" href="images/evil.svg" media-type="image/svg+xml"/>
 </manifest>
 <spine toc="ncx"><itemref idref="c1"/><itemref idref="c2"/></spine>
</package>"#).unwrap();
            z.start_file("OEBPS/nav.xhtml", deflated).unwrap();
            z.write_all(br#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol><li><a href="text/ch1.xhtml">One&nbsp;: Dunes</a></li><li><a href="text/ch%202.xhtml#start">Two: The Well</a></li></ol></nav></body></html>"#).unwrap();
            z.start_file("OEBPS/toc.ncx", deflated).unwrap();
            z.write_all(br#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><navMap><navPoint id="n1"><navLabel><text>NCX One</text></navLabel><content src="text/ch1.xhtml"/></navPoint></navMap></ncx>"#).unwrap();
            z.start_file("OEBPS/text/ch1.xhtml", deflated).unwrap();
            z.write_all("<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>x</title></head><body><h1>Dunes</h1><p>The caravan left before the sun had cleared the dunes.</p><p><img src=\"../images/cover.jpg\" alt=\"c\"/><a href=\"ch%202.xhtml\">On to the well</a></p></body></html>".as_bytes()).unwrap();
            z.start_file("OEBPS/text/ch 2.xhtml", deflated).unwrap();
            z.write_all("<html><body><h2 id=\"start\">The Well at Taoudenni</h2><p>Old Tesfaye laughed. <em>That is not the sea,</em> he said. The salt remembers.</p></body></html>".as_bytes()).unwrap();
            z.start_file("OEBPS/images/cover.jpg", stored).unwrap();
            z.write_all(b"\xFF\xD8\xFF\xE0fakejpeg\xFF\xD9").unwrap();
            z.start_file("OEBPS/images/evil.svg", stored).unwrap();
            z.write_all(b"<svg onload='alert(1)'/>").unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn reads_an_epub() {
        let mut images = Vec::new();
        let b = epub::read_epub(sample_epub(), |name, bytes| images.push((name.to_string(), bytes.len()))).unwrap();
        assert_eq!(b.title, "The Salt Road");
        assert_eq!(b.author, "J. Okafor");
        assert_eq!(b.language, "en");
        assert_eq!(b.chapters.len(), 2);
        assert_eq!(b.cover.as_deref(), Some("img/0.jpg"));
        assert_eq!(images.len(), 1, "the SVG is skipped");
        assert_eq!(b.toc.len(), 2);
        assert_eq!(b.toc[0].title, "One : Dunes");
        assert_eq!(b.toc[1].chapter, 1);
        assert_eq!(b.chapters[0].title, "Dunes");
        assert_eq!(b.chapters[1].title, "The Well at Taoudenni");
        assert!(b.chapters[0].html.contains(r#"<img src="img/0.jpg" alt="c">"#), "{}", b.chapters[0].html);
        assert!(b.chapters[0].html.contains(r##"href="#ch-1""##));
        assert!(b.chapters[1].text.contains("That is not the sea, he said."));

        let book = b.into_book("b1", "epub", "salt.epub", hash(b"x"), 100);
        assert_eq!(book.progress(), 0.0);
        let total = book.total_chars();
        assert_eq!(total, b.chapters.iter().map(|c| c.chars).sum::<usize>());
    }

    #[test]
    fn rejects_junk() {
        assert!(matches!(epub::read_epub(b"not a zip".to_vec(), |_, _| {}), Err(epub::EpubError::NotZip)));
    }

    #[test]
    fn progress_and_library() {
        let data = txt::read_txt(b"Chapter 1\n\naaaa aaaa\n\nChapter 2\n\nbbbb bbbb bbbb bbbb\n", "t.txt");
        let mut book = data.into_book("b1", "txt", "t.txt", hash(b"t"), 5);
        book.position = Position { chapter: 1, fraction: 0.5 };
        let p = book.progress();
        assert!(p > 0.4 && p < 0.8, "{p}");
        let mut lib = Library::default();
        lib.books.push(book.clone());
        let mut other = book.clone();
        other.id = "b2".into();
        other.opened_ms = 99;
        lib.books.push(other);
        assert_eq!(lib.summaries()[0].id, "b2");
        assert!(lib.by_hash(&hash(b"t")).is_some());

        let dir = std::env::temp_dir().join(format!("folio-test-{}", std::process::id()));
        lib.save(&dir.join("library.json")).unwrap();
        assert_eq!(Library::load(&dir.join("library.json")), lib);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn searches() {
        let texts = vec!["The salt road ran east.".to_string(), "Salt remembers the sea. SALT!".to_string()];
        let hits = search(&texts, "salt", 10);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[1].chapter, 1);
        assert_eq!(hits[2].matched, "SALT");
        assert!(search(&texts, "s", 10).is_empty());
        assert_eq!(search(&texts, "salt", 2).len(), 2);
        assert_ne!(colors_for("A"), ("".into(), "".into()));
    }
}
