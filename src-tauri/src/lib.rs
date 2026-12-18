//! Folio: the app's commands. Books are imported once into chapters of safe HTML (and plain
//! text for search), stored in the app's own folder, so every book opens offline and fast.

use folio_core::{epub, search, txt, Book, BookSummary, Bookmark, Hit, Library, Position};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::ipc::{InvokeBody, Request};
use tauri::{Manager, State};

struct App {
    lib: Mutex<Library>,
    data: PathBuf,
}

impl App {
    fn lib_path(&self) -> PathBuf {
        self.data.join("library.json")
    }
    fn book_dir(&self, id: &str) -> PathBuf {
        self.data.join("books").join(id)
    }
    fn save(&self, lib: &Library) -> Res<()> {
        lib.save(&self.lib_path()).map_err(|e| format!("Could not save the library: {e}"))
    }
}

type Res<T> = Result<T, String>;

fn safe_id(id: &str) -> Res<&str> {
    if !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        Ok(id)
    } else {
        Err("bad id".into())
    }
}

fn percent_decode(s: &str) -> String {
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LibraryView {
    books: Vec<BookSummary>,
    /// Absolute folder; a book's files are in books/<id>/.
    data_dir: String,
}

/// The request body as bytes. Desktop and iOS send it raw; Android's WebView cannot hand a
/// request body to the app, so there the page sends `{ "base64": "..." }` as JSON instead.
fn body_bytes<'a>(request: &'a Request<'_>) -> Option<std::borrow::Cow<'a, [u8]>> {
    use base64::Engine;
    use std::borrow::Cow;
    match request.body() {
        InvokeBody::Raw(b) => Some(Cow::Borrowed(b.as_slice())),
        InvokeBody::Json(v) => match v.get("base64").and_then(|s| s.as_str()) {
            Some(s) => base64::engine::general_purpose::STANDARD.decode(s).ok().map(Cow::Owned),
            None => v
                .as_array()?
                .iter()
                .map(|n| n.as_u64().and_then(|n| u8::try_from(n).ok()))
                .collect::<Option<Vec<u8>>>()
                .map(Cow::Owned),
        },
    }
}


#[tauri::command]
fn library(state: State<App>) -> LibraryView {
    let lib = state.lib.lock().unwrap();
    LibraryView { books: lib.summaries(), data_dir: state.data.to_string_lossy().into_owned() }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Imported {
    book: BookSummary,
    /// The same file was already in the library.
    duplicate: bool,
}

/// Imports a book. Body: the file's bytes. Headers: `x-name` (URL-encoded file name),
/// `x-id` (new book id), `x-now` (epoch ms).
#[tauri::command]
fn book_import(state: State<App>, request: Request<'_>) -> Res<Imported> {
    let Some(bytes) = body_bytes(&request) else {
        return Err("expected the book's bytes".into());
    };
    let bytes: &[u8] = &bytes;
    let header = |n: &str| request.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let name = percent_decode(&header("x-name"));
    let id = header("x-id");
    let id = safe_id(&id)?.to_string();
    let now: i64 = header("x-now").parse().unwrap_or(0);

    let hash = folio_core::hash(bytes);
    if let Some(b) = state.lib.lock().unwrap().by_hash(&hash) {
        return Ok(Imported { book: b.summary(), duplicate: true });
    }

    let lower = name.to_lowercase();
    let is_epub = lower.ends_with(".epub") || bytes.starts_with(b"PK\x03\x04");
    let dir = state.book_dir(&id);
    std::fs::create_dir_all(dir.join("img")).map_err(|e| e.to_string())?;
    let result = if is_epub {
        let img_dir = dir.clone();
        epub::read_epub(bytes.to_vec(), |file, data| {
            let _ = std::fs::write(img_dir.join(file), data);
        })
        .map_err(|e| e.to_string())
    } else if lower.ends_with(".txt") || std::str::from_utf8(&bytes[..bytes.len().min(4096)]).is_ok() {
        Ok(txt::read_txt(bytes, &name))
    } else {
        Err("Folio opens EPUB and TXT books. This file is neither.".to_string())
    };
    let data = match result {
        Ok(d) => d,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
    };
    for (i, c) in data.chapters.iter().enumerate() {
        std::fs::write(dir.join(format!("c{i}.html")), &c.html).map_err(|e| format!("Could not save the book: {e}"))?;
        std::fs::write(dir.join(format!("c{i}.txt")), &c.text).map_err(|e| format!("Could not save the book: {e}"))?;
    }
    let book = data.into_book(&id, if is_epub { "epub" } else { "txt" }, &name, hash, now);
    let summary = book.summary();
    let mut lib = state.lib.lock().unwrap();
    lib.books.push(book);
    state.save(&lib)?;
    Ok(Imported { book: summary, duplicate: false })
}

#[tauri::command]
fn book_get(state: State<App>, id: String) -> Res<Book> {
    let lib = state.lib.lock().unwrap();
    lib.get(&id).cloned().ok_or_else(|| "That book is no longer in your library.".into())
}

#[tauri::command]
fn book_chapter(state: State<App>, id: String, index: usize) -> Res<String> {
    let path = state.book_dir(safe_id(&id)?).join(format!("c{index}.html"));
    std::fs::read_to_string(path).map_err(|_| "This chapter could not be read.".into())
}

#[tauri::command]
fn book_open(state: State<App>, id: String, now: i64) -> Res<()> {
    let mut lib = state.lib.lock().unwrap();
    let b = lib.get_mut(&id).ok_or("That book is no longer in your library.")?;
    b.opened_ms = now;
    state.save(&lib)
}

#[tauri::command]
fn book_position(state: State<App>, id: String, chapter: usize, fraction: f64) -> Res<()> {
    let mut lib = state.lib.lock().unwrap();
    let b = lib.get_mut(&id).ok_or("That book is no longer in your library.")?;
    b.position = Position { chapter: chapter.min(b.chapters.len().saturating_sub(1)), fraction: fraction.clamp(0.0, 1.0) };
    if b.progress() >= 0.995 {
        b.finished = true;
    }
    state.save(&lib)
}

#[tauri::command]
fn book_finished(state: State<App>, id: String, finished: bool) -> Res<BookSummary> {
    let mut lib = state.lib.lock().unwrap();
    let b = lib.get_mut(&id).ok_or("That book is no longer in your library.")?;
    b.finished = finished;
    if !finished && b.progress() >= 0.995 {
        b.position = Position::default();
    }
    let s = b.summary();
    state.save(&lib)?;
    Ok(s)
}

#[tauri::command]
fn bookmark_add(state: State<App>, id: String, mark: Bookmark) -> Res<Book> {
    let mut lib = state.lib.lock().unwrap();
    let b = lib.get_mut(&id).ok_or("That book is no longer in your library.")?;
    safe_id(&mark.id)?;
    b.bookmarks.retain(|m| m.id != mark.id);
    b.bookmarks.push(mark);
    b.bookmarks.sort_by(|x, y| (x.chapter, x.fraction).partial_cmp(&(y.chapter, y.fraction)).unwrap());
    let out = b.clone();
    state.save(&lib)?;
    Ok(out)
}

#[tauri::command]
fn bookmark_remove(state: State<App>, id: String, mark: String) -> Res<Book> {
    let mut lib = state.lib.lock().unwrap();
    let b = lib.get_mut(&id).ok_or("That book is no longer in your library.")?;
    b.bookmarks.retain(|m| m.id != mark);
    let out = b.clone();
    state.save(&lib)?;
    Ok(out)
}

#[tauri::command]
fn book_delete(state: State<App>, id: String) -> Res<()> {
    let mut lib = state.lib.lock().unwrap();
    lib.books.retain(|b| b.id != id);
    state.save(&lib)?;
    let _ = std::fs::remove_dir_all(state.book_dir(safe_id(&id)?));
    Ok(())
}

#[tauri::command]
fn book_search(state: State<App>, id: String, query: String) -> Res<Vec<Hit>> {
    let n = {
        let lib = state.lib.lock().unwrap();
        lib.get(&id).map(|b| b.chapters.len()).ok_or("That book is no longer in your library.")?
    };
    let dir = state.book_dir(safe_id(&id)?);
    let texts: Vec<String> = (0..n).map(|i| std::fs::read_to_string(dir.join(format!("c{i}.txt"))).unwrap_or_default()).collect();
    Ok(search(&texts, &query, 200))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_mobilekit::init())
        .setup(|app| {
            let data = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("folio"));
            let _ = std::fs::create_dir_all(data.join("books"));
            let lib = Library::load(&data.join("library.json"));
            app.manage(App { lib: Mutex::new(lib), data });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            library,
            book_import,
            book_get,
            book_chapter,
            book_open,
            book_position,
            book_finished,
            bookmark_add,
            bookmark_remove,
            book_delete,
            book_search,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Folio");
}
