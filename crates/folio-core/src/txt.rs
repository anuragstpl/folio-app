//! Plain-text books: split into chapters at "Chapter ..." headings, or into even parts.

use crate::html::escape;
use crate::{BookData, Chapter, TocEntry};

fn is_heading(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() || t.chars().count() > 70 {
        return false;
    }
    let lower = t.to_lowercase();
    let starts = ["chapter ", "chapter\u{a0}", "part ", "book ", "prologue", "epilogue", "प्रस्तावना", "अध्याय "];
    if starts.iter().any(|s| lower.starts_with(s)) {
        // "Chapter 1", "CHAPTER IV.", "Chapter One: The Road", "Part Two"
        let rest = lower.split_whitespace().nth(1).unwrap_or("");
        return lower.starts_with("prologue")
            || lower.starts_with("epilogue")
            || rest.chars().next().is_some_and(|c| c.is_ascii_digit())
            || rest.trim_matches(|c: char| !c.is_alphanumeric()).chars().all(|c| "ivxlcdm".contains(c))
            || [
                "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
                "first", "second", "third", "last",
            ]
            .iter()
            .any(|w| rest.starts_with(w))
            || !rest.is_empty() && lower.starts_with("अध्याय");
    }
    false
}

fn paragraphs(text: &str) -> Vec<String> {
    let blank_separated = text.contains("\n\n");
    let mut out = Vec::new();
    let mut cur = String::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if blank_separated {
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(l);
        } else {
            out.push(l.to_string());
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn chapter(title: &str, paras: &[String]) -> Chapter {
    let mut html = String::new();
    if !title.is_empty() {
        html.push_str(&format!("<h2>{}</h2>\n", escape(title)));
    }
    for p in paras {
        html.push_str(&format!("<p>{}</p>\n", escape(p)));
    }
    let text = std::iter::once(title.to_string())
        .filter(|t| !t.is_empty())
        .chain(paras.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n");
    Chapter { title: title.to_string(), chars: text.chars().count(), html, text }
}

/// Reads a .txt book. `name` is the file name, used as the title.
pub fn read_txt(bytes: &[u8], name: &str) -> BookData {
    let text = crate::epub::decode_text(bytes).replace("\r\n", "\n").replace('\r', "\n");
    let paras = paragraphs(&text);

    // Split at headings if the book has at least two.
    let heads: Vec<usize> = paras.iter().enumerate().filter(|(_, p)| is_heading(p)).map(|(i, _)| i).collect();
    let mut chapters = Vec::new();
    if heads.len() >= 2 {
        if heads[0] > 0 {
            chapters.push(chapter("", &paras[..heads[0]]));
        }
        for (k, &h) in heads.iter().enumerate() {
            let end = heads.get(k + 1).copied().unwrap_or(paras.len());
            chapters.push(chapter(paras[h].trim(), &paras[h + 1..end]));
        }
    } else {
        // Even parts of about 12,000 characters, cut between paragraphs.
        let mut start = 0;
        let mut size = 0;
        for (i, p) in paras.iter().enumerate() {
            size += p.len();
            if size >= 12_000 || i + 1 == paras.len() {
                let n = chapters.len() + 1;
                chapters.push(chapter(&format!("Part {n}"), &paras[start..=i]));
                start = i + 1;
                size = 0;
            }
        }
        if chapters.len() == 1 {
            chapters[0].title.clear();
            chapters[0].html = chapters[0].html.splitn(2, '\n').nth(1).unwrap_or("").to_string();
        }
    }
    if chapters.is_empty() {
        chapters.push(chapter("", &[]));
    }
    let toc = chapters
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.title.is_empty())
        .map(|(i, c)| TocEntry { title: c.title.clone(), chapter: i, depth: 0 })
        .collect();
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
    BookData {
        title: stem.replace(['_', '-'], " ").trim().to_string(),
        author: String::new(),
        language: String::new(),
        chapters,
        toc,
        cover: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_at_headings() {
        let t = "Preface text.\n\nCHAPTER I.\n\nIt was a dark night.\nStill dark.\n\nChapter Two: The Road\n\nMorning <came> & went.\n";
        let b = read_txt(t.as_bytes(), "my_book.txt");
        assert_eq!(b.title, "my book");
        assert_eq!(b.chapters.len(), 3);
        assert_eq!(b.chapters[1].title, "CHAPTER I.");
        assert!(b.chapters[1].html.contains("<p>It was a dark night. Still dark.</p>"));
        assert!(b.chapters[2].html.contains("Morning &lt;came&gt; &amp; went."));
        assert_eq!(b.toc.len(), 2);
    }

    #[test]
    fn splits_long_text_into_parts() {
        let para = "word ".repeat(400);
        let t: String = (0..20).map(|_| format!("{para}\n\n")).collect();
        let b = read_txt(t.as_bytes(), "x.txt");
        assert!(b.chapters.len() >= 3);
        assert_eq!(b.chapters[0].title, "Part 1");
        assert!(!is_heading("Chapter and verse of a long sentence that is not a heading at all, clearly"));
        assert!(is_heading("Chapter 12"));
        assert!(is_heading("PART ONE"));
    }
}
