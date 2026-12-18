// The library: Rust commands in the app, an in-memory stand-in in the browser preview.
import { call, callRaw, fileSrc, inApp } from "./native";

export interface Summary {
  id: string;
  title: string;
  author: string;
  cover: string | null;
  colors: [string, string];
  progress: number;
  minutesLeft: number;
  chapterTitle: string;
  chapterNumber: number;
  finished: boolean;
  openedMs: number;
  addedMs: number;
}

export interface TocEntry {
  title: string;
  chapter: number;
  depth: number;
}

export interface Bookmark {
  id: string;
  chapter: number;
  fraction: number;
  snippet: string;
  createdMs: number;
}

export interface Book {
  id: string;
  title: string;
  author: string;
  language: string;
  format: string;
  chapters: { title: string; chars: number }[];
  toc: TocEntry[];
  cover: string | null;
  colors: [string, string];
  position: { chapter: number; fraction: number };
  finished: boolean;
  bookmarks: Bookmark[];
}

export interface Hit {
  chapter: number;
  fraction: number;
  before: string;
  matched: string;
  after: string;
}

let dataDir = "";

/** URL of a file inside a book's folder (cover or chapter image). */
export function bookFile(id: string, rel: string): string {
  if (!inApp) return memFiles.get(`${id}/${rel}`) ?? "";
  const sep = dataDir.includes("\\") ? "\\" : "/";
  return fileSrc([dataDir, "books", id, ...rel.split("/")].join(sep));
}

export function newId(): string {
  const r = new Uint8Array(4);
  crypto.getRandomValues(r);
  return Date.now().toString(36) + Array.from(r, (b) => b.toString(16).padStart(2, "0")).join("");
}

// ---- Browser stand-in --------------------------------------------------------------

interface MemBook extends Book {
  html: string[];
  addedMs: number;
  openedMs: number;
}
const mem: MemBook[] = [];
const memFiles = new Map<string, string>();

function memProgress(b: MemBook): number {
  const total = b.chapters.reduce((a, c) => a + c.chars, 0) || 1;
  const before = b.chapters.slice(0, b.position.chapter).reduce((a, c) => a + c.chars, 0);
  const here = b.chapters[b.position.chapter]?.chars ?? 0;
  return Math.min(1, (before + here * b.position.fraction) / total);
}

function memSummary(b: MemBook): Summary {
  const p = memProgress(b);
  const total = b.chapters.reduce((a, c) => a + c.chars, 0);
  return {
    id: b.id,
    title: b.title,
    author: b.author,
    cover: b.cover,
    colors: b.colors,
    progress: p,
    minutesLeft: Math.ceil(((1 - p) * total) / 1000),
    chapterTitle: b.chapters[b.position.chapter]?.title ?? "",
    chapterNumber: b.position.chapter + 1,
    finished: b.finished,
    openedMs: b.openedMs,
    addedMs: b.addedMs,
  };
}

export function seedDemo(books: MemBook[], files: [string, string][] = []): void {
  mem.splice(0, mem.length, ...books);
  files.forEach(([k, v]) => memFiles.set(k, v));
}
export type { MemBook };

function textOf(html: string): string {
  const d = document.createElement("div");
  d.innerHTML = html;
  return d.textContent ?? "";
}

// ---- API ---------------------------------------------------------------------------

export const api = {
  async library(): Promise<Summary[]> {
    if (inApp) {
      const v = await call<{ books: Summary[]; dataDir: string }>("library");
      dataDir = v.dataDir;
      return v.books;
    }
    return mem.map(memSummary).sort((a, b) => Math.max(b.openedMs, b.addedMs) - Math.max(a.openedMs, a.addedMs));
  },

  async importFile(file: File): Promise<{ book: Summary; duplicate: boolean }> {
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (inApp)
      return await callRaw("book_import", bytes, {
        "x-name": encodeURIComponent(file.name),
        "x-id": newId(),
        "x-now": String(Date.now()),
      });
    // Browser: TXT only, as a rough preview.
    const text = new TextDecoder().decode(bytes);
    const paras = text.split(/\n\s*\n/).map((p) => p.trim()).filter(Boolean);
    const html = paras.map((p) => `<p>${p.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]!)}</p>`).join("\n");
    const b: MemBook = {
      id: newId(),
      title: file.name.replace(/\.[^.]+$/, ""),
      author: "",
      language: "",
      format: "txt",
      chapters: [{ title: "", chars: text.length }],
      toc: [],
      cover: null,
      colors: ["#2E6E5E", "#F1F7F4"],
      position: { chapter: 0, fraction: 0 },
      finished: false,
      bookmarks: [],
      html: [html],
      addedMs: Date.now(),
      openedMs: 0,
    };
    mem.push(b);
    return { book: memSummary(b), duplicate: false };
  },

  async book(id: string): Promise<Book> {
    if (inApp) return await call<Book>("book_get", { id });
    const b = mem.find((x) => x.id === id);
    if (!b) throw new Error("That book is no longer in your library.");
    return structuredClone({ ...b, html: undefined }) as Book;
  },

  async chapter(id: string, index: number): Promise<string> {
    if (inApp) return await call<string>("book_chapter", { id, index });
    return mem.find((x) => x.id === id)?.html[index] ?? "";
  },

  async open(id: string): Promise<void> {
    if (inApp) return await call("book_open", { id, now: Date.now() });
    const b = mem.find((x) => x.id === id);
    if (b) b.openedMs = Date.now();
  },

  async position(id: string, chapter: number, fraction: number): Promise<void> {
    if (inApp) return await call("book_position", { id, chapter, fraction });
    const b = mem.find((x) => x.id === id);
    if (b) {
      b.position = { chapter, fraction };
      if (memProgress(b) >= 0.995) b.finished = true;
    }
  },

  async finished(id: string, finished: boolean): Promise<void> {
    if (inApp) {
      await call("book_finished", { id, finished });
      return;
    }
    const b = mem.find((x) => x.id === id);
    if (b) b.finished = finished;
  },

  async addBookmark(id: string, mark: Bookmark): Promise<Book> {
    if (inApp) return await call<Book>("bookmark_add", { id, mark });
    const b = mem.find((x) => x.id === id)!;
    b.bookmarks = [...b.bookmarks.filter((m) => m.id !== mark.id), mark].sort(
      (x, y) => x.chapter - y.chapter || x.fraction - y.fraction,
    );
    return api.book(id);
  },

  async removeBookmark(id: string, mark: string): Promise<Book> {
    if (inApp) return await call<Book>("bookmark_remove", { id, mark });
    const b = mem.find((x) => x.id === id)!;
    b.bookmarks = b.bookmarks.filter((m) => m.id !== mark);
    return api.book(id);
  },

  async remove(id: string): Promise<void> {
    if (inApp) return await call("book_delete", { id });
    const i = mem.findIndex((x) => x.id === id);
    if (i >= 0) mem.splice(i, 1);
  },

  async search(id: string, query: string): Promise<Hit[]> {
    if (inApp) return await call<Hit[]>("book_search", { id, query });
    const b = mem.find((x) => x.id === id);
    if (!b || query.trim().length < 2) return [];
    const q = query.trim().toLowerCase();
    const hits: Hit[] = [];
    b.html.forEach((h, ci) => {
      const t = textOf(h);
      const low = t.toLowerCase();
      let i = low.indexOf(q);
      while (i >= 0 && hits.length < 200) {
        hits.push({
          chapter: ci,
          fraction: i / Math.max(1, t.length),
          before: t.slice(Math.max(0, i - 40), i),
          matched: t.slice(i, i + q.length),
          after: t.slice(i + q.length, i + q.length + 60),
        });
        i = low.indexOf(q, i + q.length);
      }
    });
    return hits;
  },
};
