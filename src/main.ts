import { api, bookFile, newId, type Book, type Hit, type Summary } from "./data";
import { inApp, kit, onMobile, platform, setBars, setupChrome } from "./native";
import { Pager } from "./pager";
import { chunks, setOnDone, speak, stopSpeaking } from "./speech";
import { $, closeSheet, confirmSheet, h, openSheet, sheetOpen, toast, whenSheetCloses } from "./ui";
import { BANNER_AD_UNIT } from "./ads";
import { askIfDue, noteGoodMoment } from "./review";

// ---- Settings ------------------------------------------------------------------------

type Theme = "white" | "sepia" | "dark" | "eink";
const THEMES: { key: Theme; name: string; bg: string; fg: string; muted: string; line: string }[] = [
  { key: "white", name: "White", bg: "#FFFFFF", fg: "#16181D", muted: "#6B7079", line: "#ECECE8" },
  { key: "sepia", name: "Sepia", bg: "#F6EFDF", fg: "#2B2419", muted: "#7A6E58", line: "#E6DBC4" },
  { key: "dark", name: "Dark", bg: "#16181D", fg: "#E9E7E2", muted: "#9A9CA3", line: "#2A2D33" },
  { key: "eink", name: "E-ink", bg: "#FFFFFF", fg: "#000000", muted: "#000000", line: "#000000" },
];
const SIZES = [14, 16, 18, 20, 22, 24, 26, 28, 30];

const prefs = (() => {
  const d = { theme: "sepia" as Theme, size: 2, filter: "all" as "all" | "reading" | "finished" };
  try {
    return { ...d, ...JSON.parse(localStorage.getItem("folio.v1") ?? "{}") };
  } catch {
    return d;
  }
})();
function savePrefs(): void {
  try {
    localStorage.setItem("folio.v1", JSON.stringify(prefs));
  } catch {
    /* ignore */
  }
}

// ---- Library ------------------------------------------------------------------------

let books: Summary[] = [];

function coverEl(b: { id: string; title: string; author: string; cover: string | null; colors: [string, string]; finished?: boolean }): HTMLElement {
  const el = h(
    "span",
    { class: "cover", style: `background:${b.colors[0]};color:${b.colors[1]}` },
    h("span", { class: "ct", text: b.title }),
    h("span", { class: "ca", text: b.author || " " }),
  );
  if (b.cover) {
    const img = h("img", { src: bookFile(b.id, b.cover), alt: "" });
    img.addEventListener("error", () => img.remove());
    el.append(img);
  }
  if (b.finished)
    el.append(
      h("span", {
        class: "done",
        html: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>',
      }),
    );
  return el;
}

function minutes(m: number): string {
  if (m < 1) return "almost done";
  if (m < 60) return `about ${m} min left`;
  const hrs = Math.floor(m / 60);
  const mm = m % 60;
  return `about ${hrs} h${mm ? ` ${mm} min` : ""} left`;
}

async function loadLibrary(): Promise<void> {
  books = await api.library();
  renderLibrary();
}

function renderLibrary(): void {
  const q = ($("search") as HTMLInputElement).value.trim().toLowerCase();
  const reading = books.filter((b) => b.progress > 0.001 && !b.finished);
  const finished = books.filter((b) => b.finished);
  $("empty").hidden = books.length > 0;
  $("offline-badge").hidden = books.length === 0;
  $("offline-text").textContent = books.length === 1 ? "Your book opens offline" : `All ${books.length} books open offline`;

  // Continue reading: the most recently opened book that isn't finished.
  const cont = books.find((b) => b.openedMs > 0 && !b.finished);
  const box = $("continue");
  box.hidden = !cont || !!q;
  if (cont) {
    const pct = Math.round(cont.progress * 100);
    box.replaceChildren(
      coverEl(cont),
      h(
        "div",
        { class: "cont-body" },
        h("div", { class: "cont-label", text: "CONTINUE READING" }),
        h("div", { class: "cont-title", text: cont.title }),
        h("div", {
          class: "cont-meta",
          text: `${cont.chapterTitle && cont.chapterTitle.length < 34 ? cont.chapterTitle : `Chapter ${cont.chapterNumber}`} · ${minutes(cont.minutesLeft)}`,
        }),
        h("div", { class: "bar-row" }, h("div", { class: "bar" }, h("i", { style: `width:${pct}%` })), h("b", { text: `${pct}%` })),
        h("button", { class: "btn-dark", text: "Continue", onclick: () => void openBook(cont.id) }),
      ),
    );
  }

  const counts = { all: books.length, reading: reading.length, finished: finished.length };
  const labels = { all: "All", reading: "Reading", finished: "Finished" };
  $("filters").hidden = books.length === 0;
  $("filters").replaceChildren(
    ...(["all", "reading", "finished"] as const).map((k) =>
      h("button", {
        role: "tab",
        "aria-selected": String(prefs.filter === k),
        text: `${labels[k]} ${counts[k]}`,
        onclick: () => {
          prefs.filter = k;
          savePrefs();
          renderLibrary();
        },
      }),
    ),
  );

  let list = prefs.filter === "reading" ? reading : prefs.filter === "finished" ? finished : books;
  if (q) list = books.filter((b) => b.title.toLowerCase().includes(q) || b.author.toLowerCase().includes(q));
  const grid = $("grid");
  grid.replaceChildren();
  for (const b of list) {
    const btn = h(
      "button",
      { class: "book", "aria-label": `${b.title}${b.author ? `, ${b.author}` : ""}` },
      coverEl(b),
      b.progress > 0.001 && !b.finished ? h("span", { class: "prog" }, h("i", { style: `width:${Math.round(b.progress * 100)}%` })) : null,
      h("span", { class: "who", text: b.author || "Unknown author" }),
    );
    let timer = 0;
    let long = false;
    btn.addEventListener("pointerdown", () => {
      long = false;
      timer = window.setTimeout(() => {
        long = true;
        bookMenu(b);
      }, 550);
    });
    const cancel = () => clearTimeout(timer);
    btn.addEventListener("pointerup", cancel);
    btn.addEventListener("pointerleave", cancel);
    btn.addEventListener("pointercancel", cancel);
    btn.addEventListener("contextmenu", (e) => e.preventDefault());
    btn.addEventListener("click", () => {
      if (!long) void openBook(b.id);
    });
    grid.append(btn);
  }
  if (books.length && !list.length)
    grid.append(h("div", { class: "no-match", text: q ? "No books match." : prefs.filter === "finished" ? "No finished books yet." : "Nothing in progress." }));
}

function bookMenu(b: Summary): void {
  openSheet(
    h("h2", { text: b.title }),
    b.author ? h("p", { text: b.author }) : "",
    h("button", { class: "menu-btn", text: "Open", onclick: () => (closeSheet(), void openBook(b.id)) }),
    h("button", {
      class: "menu-btn",
      text: b.finished ? "Mark as not finished" : "Mark as finished",
      onclick: async () => {
        closeSheet();
        await api.finished(b.id, !b.finished);
        await loadLibrary();
      },
    }),
    h("button", {
      class: "menu-btn danger",
      text: "Remove from library",
      onclick: async () => {
        closeSheet();
        const ok = await confirmSheet(
          `Remove “${b.title}”?`,
          "Folio's copy, your place in it and its bookmarks are deleted. The original file on your phone is not touched.",
          "Remove",
          true,
        );
        if (ok) {
          await api.remove(b.id);
          await loadLibrary();
        }
      },
    }),
  );
}

async function importFiles(files: FileList | File[]): Promise<void> {
  const list = [...files];
  if (!list.length) return;
  let added = 0;
  let dupes = 0;
  const failed: string[] = [];
  for (const f of list) {
    toast(list.length > 1 ? `Adding ${added + dupes + failed.length + 1} of ${list.length}…` : `Adding “${f.name}”…`, 60000);
    try {
      const r = await api.importFile(f);
      if (r.duplicate) dupes++;
      else added++;
    } catch (e) {
      failed.push(`${f.name}: ${e instanceof Error ? e.message : String(e)}`);
    }
  }
  await loadLibrary();
  const parts = [];
  if (added) parts.push(`${added} book${added === 1 ? "" : "s"} added`);
  if (dupes) parts.push(`${dupes} already in your library`);
  if (failed.length) parts.push(`${failed.length} couldn't be opened`);
  toast(parts.join(" · ") || "Nothing added", failed.length ? 5000 : 2600);
  if (failed.length) console.warn(failed);
  if (failed.length === 1 && !added && !dupes) toast(failed[0], 5000);
}

$("btn-add").addEventListener("click", () => ($("file-input") as HTMLInputElement).click());
$("btn-add-empty").addEventListener("click", () => ($("file-input") as HTMLInputElement).click());
$("file-input").addEventListener("change", async (e) => {
  const input = e.target as HTMLInputElement;
  const files = input.files ? [...input.files] : [];
  input.value = "";
  await importFiles(files);
});
$("btn-search").addEventListener("click", () => {
  const row = $("search-row");
  row.hidden = !row.hidden;
  if (!row.hidden) ($("search") as HTMLInputElement).focus();
  else {
    ($("search") as HTMLInputElement).value = "";
    renderLibrary();
  }
});
$("search").addEventListener("input", () => renderLibrary());

// ---- Reader -------------------------------------------------------------------------

const pager = new Pager($("page"), $("flow"));
let book: Book | null = null;
let chapter = 0;
let saveTimer = 0;
let speaking = false;

function applyTheme(): void {
  const t = THEMES.find((x) => x.key === prefs.theme) ?? THEMES[1];
  const s = document.documentElement.style;
  s.setProperty("--rbg", t.bg);
  s.setProperty("--rfg", t.fg);
  s.setProperty("--rmuted", t.muted);
  s.setProperty("--rline", t.line);
  s.setProperty("--rsize", `${SIZES[prefs.size] ?? 18}px`);
  const r = $("screen-reader");
  r.classList.toggle("dark", t.key === "dark");
  r.classList.toggle("eink", t.key === "eink");
  if (!$("screen-reader").hidden) {
    setBars(t.key === "dark");
    recolorBanner(t.key === "dark" ? "#16181D" : t.bg);
  }
  $("themes").replaceChildren(
    ...THEMES.map((x) =>
      h(
        "button",
        {
          role: "radio",
          "aria-checked": String(x.key === t.key),
          onclick: () => {
            prefs.theme = x.key;
            savePrefs();
            applyTheme();
          },
        },
        h("span", {
          class: "sw",
          style: `background:${x.bg};color:${x.fg};${x.key === "eink" && x.key !== t.key ? "border:2px solid #000" : ""}`,
          text: "Aa",
        }),
        x.name,
      ),
    ),
  );
}

function recolorBanner(color: string): void {
  if (!onMobile) return;
  const adUnitId = platform === "ios" ? BANNER_AD_UNIT.ios : BANNER_AD_UNIT.android;
  void kit("show_banner", { adUnitId, background: color }).catch(() => {});
}

function totalChars(): number {
  return book ? book.chapters.reduce((a, c) => a + c.chars, 0) || 1 : 1;
}

function bookFraction(): number {
  if (!book) return 0;
  const before = book.chapters.slice(0, chapter).reduce((a, c) => a + c.chars, 0);
  return Math.min(1, (before + (book.chapters[chapter]?.chars ?? 0) * pager.fraction()) / totalChars());
}

function chapterName(i: number): string {
  if (!book) return "";
  const t = book.chapters[i]?.title;
  // The deepest TOC entry pointing at this chapter, else the chapter's own heading.
  const tocTitle = [...book.toc].reverse().find((e) => e.chapter === i)?.title;
  return tocTitle || t || `Chapter ${i + 1}`;
}

function renderStatus(): void {
  if (!book) return;
  const pct = Math.round(bookFraction() * 100);
  $("pos-chapter").textContent = `${chapterName(chapter)}`;
  $("pos-pct").textContent = `${pct}%`;
  ($("pos-slider") as HTMLInputElement).value = String(Math.round(bookFraction() * 1000));
  $("foot-left").textContent = book.chapters.length > 1 ? chapterName(chapter) : book.title;
  $("foot-right").textContent = `${pager.page + 1} / ${pager.pages}`;
  const range = [pager.fraction(), (pager.page + 1) / pager.pages];
  const marked = book.bookmarks.some((m) => m.chapter === chapter && m.fraction >= range[0] - 1e-6 && m.fraction < range[1]);
  $("btn-mark").setAttribute("aria-pressed", String(marked));
}

function savePosition(): void {
  if (!book) return;
  clearTimeout(saveTimer);
  const id = book.id;
  const ch = chapter;
  const f = pager.fraction();
  book.position = { chapter: ch, fraction: f };
  saveTimer = window.setTimeout(() => void api.position(id, ch, f).catch(() => {}), 400);
}

async function showChapter(i: number, at: number | "end" | { anchor: string } | { search: string; fraction: number }): Promise<void> {
  if (!book) return;
  i = Math.max(0, Math.min(book.chapters.length - 1, i));
  const html = await api.chapter(book.id, i);
  chapter = i;
  const id = book.id;
  await pager.setHTML(html, (src) => (src.startsWith("img/") ? bookFile(id, src) : ""));
  let page = 0;
  if (at === "end") page = pager.pages - 1;
  else if (typeof at === "number") page = pager.pageForFraction(at);
  else if ("anchor" in at) {
    const el = at.anchor ? pager.flow.querySelector(`[id="${CSS.escape(at.anchor)}"]`) : null;
    page = el ? pager.pageOf(el) : 0;
  } else if ("search" in at) {
    const mark = pager.markNear(at.search, at.fraction);
    page = mark ? pager.pageOf(mark) : pager.pageForFraction(at.fraction);
  }
  pager.go(page, true);
  renderStatus();
  savePosition();
}

async function turn(dir: 1 | -1): Promise<void> {
  if (!book) return;
  if (dir === 1) {
    if (pager.page < pager.pages - 1) pager.go(pager.page + 1, prefs.theme === "eink");
    else if (chapter < book.chapters.length - 1) await showChapter(chapter + 1, 0);
    else {
      toast("The end. You've finished this book.");
      noteGoodMoment(4);
      await api.position(book.id, chapter, 1);
      return;
    }
  } else {
    if (pager.page > 0) pager.go(pager.page - 1, prefs.theme === "eink");
    else if (chapter > 0) await showChapter(chapter - 1, "end");
    else return;
  }
  renderStatus();
  savePosition();
}

let readingSince = 0;

async function openBook(id: string): Promise<void> {
  try {
    book = await api.book(id);
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e));
    return;
  }
  void api.open(id);
  readingSince = Date.now();
  $("reader-book-title").textContent = book.title;
  $("screen-library").hidden = true;
  $("screen-reader").hidden = false;
  $("panel").hidden = true;
  history.pushState({ reader: id }, "");
  applyTheme();
  void kit("keep_awake", { on: true }).catch(() => {});
  await showChapter(book.position.chapter ?? 0, book.position.fraction ?? 0);
}

async function closeReader(fromHistory = false): Promise<void> {
  if ($("screen-reader").hidden) return;
  stopListening();
  if (book) await api.position(book.id, chapter, pager.fraction()).catch(() => {});
  book = null;
  $("screen-reader").hidden = true;
  $("screen-library").hidden = false;
  setBars(false);
  recolorBanner("#F0F0EC");
  void kit("keep_awake", { on: false }).catch(() => {});
  if (!fromHistory && history.state?.reader) history.back();
  await loadLibrary();
  // Ten minutes or more of reading counts toward asking for a rating, asked here in the library.
  if (readingSince && Date.now() - readingSince >= 10 * 60_000) noteGoodMoment();
  readingSince = 0;
  askIfDue(4);
}

// Taps and swipes on the page.
let touch: { x: number; y: number; t: number } | null = null;
$("page").addEventListener("touchstart", (e) => {
  const t = (e as TouchEvent).touches[0];
  touch = { x: t.clientX, y: t.clientY, t: Date.now() };
}, { passive: true });
$("page").addEventListener("touchend", (e) => {
  if (!touch) return;
  const t = (e as TouchEvent).changedTouches[0];
  const dx = t.clientX - touch.x;
  const dy = t.clientY - touch.y;
  touch = null;
  if (Math.abs(dx) > 45 && Math.abs(dx) > Math.abs(dy) * 1.3) {
    e.preventDefault();
    void turn(dx < 0 ? 1 : -1);
  }
});
$("page").addEventListener("click", (e) => {
  const a = (e.target as HTMLElement).closest("a");
  if (a) {
    e.preventDefault();
    const href = a.getAttribute("href") ?? "";
    const m = href.match(/^#ch-(\d+)(?::(.*))?$/);
    if (m) void showChapter(Number(m[1]), { anchor: m[2] ?? "" });
    else if (href.startsWith("#")) {
      const el = pager.flow.querySelector(`[id="${CSS.escape(href.slice(1))}"]`);
      if (el) {
        pager.go(pager.pageOf(el));
        renderStatus();
        savePosition();
      }
    } else if (/^https?:/.test(href)) toast("Links to websites open in your browser: copy it from the book if you need it.");
    return;
  }
  if (!$("panel").hidden) {
    $("panel").hidden = true;
    return;
  }
  const r = $("page").getBoundingClientRect();
  const x = (e.clientX - r.left) / r.width;
  if (x < 0.3) void turn(-1);
  else if (x > 0.7) void turn(1);
  else $("panel").hidden = false;
});
document.addEventListener("keydown", (e) => {
  if ($("screen-reader").hidden || sheetOpen()) return;
  if (e.key === "ArrowRight" || e.key === "PageDown" || e.key === " ") void turn(1);
  if (e.key === "ArrowLeft" || e.key === "PageUp") void turn(-1);
});

$("pos-slider").addEventListener("change", async (e) => {
  if (!book) return;
  const target = Number((e.target as HTMLInputElement).value) / 1000 * totalChars();
  let acc = 0;
  for (let i = 0; i < book.chapters.length; i++) {
    const c = book.chapters[i].chars;
    if (acc + c >= target || i === book.chapters.length - 1) {
      await showChapter(i, c ? Math.min(0.999, (target - acc) / c) : 0);
      return;
    }
    acc += c;
  }
});

async function refit(): Promise<void> {
  if (!book) return;
  const f = pager.fraction();
  pager.layout();
  pager.measure();
  pager.go(pager.pageForFraction(f), true);
  renderStatus();
}

$("font-smaller").addEventListener("click", () => {
  prefs.size = Math.max(0, prefs.size - 1);
  savePrefs();
  applyTheme();
  void refit();
});
$("font-larger").addEventListener("click", () => {
  prefs.size = Math.min(SIZES.length - 1, prefs.size + 1);
  savePrefs();
  applyTheme();
  void refit();
});
window.addEventListener("resize", () => void refit());

$("reader-back").addEventListener("click", () => void closeReader());

// Bookmarks.
$("btn-mark").addEventListener("click", async () => {
  if (!book) return;
  const range = [pager.fraction(), (pager.page + 1) / pager.pages];
  const existing = book.bookmarks.filter((m) => m.chapter === chapter && m.fraction >= range[0] - 1e-6 && m.fraction < range[1]);
  if (existing.length) {
    for (const m of existing) book = await api.removeBookmark(book.id, m.id);
    toast("Bookmark removed");
  } else {
    book = await api.addBookmark(book.id, {
      id: newId(),
      chapter,
      fraction: pager.fraction(),
      snippet: pager.snippet(),
      createdMs: Date.now(),
    });
    toast("Page bookmarked");
  }
  renderStatus();
});

// Contents and bookmarks sheet.
function contentsSheet(tab: "toc" | "marks" = "toc"): void {
  if (!book) return;
  const b = book;
  const list = h("div", { class: "list" });
  const tabs = h("div", { class: "tabs2", role: "tablist" });
  const render = (t: "toc" | "marks") => {
    tabs.replaceChildren(
      h("button", { role: "tab", "aria-selected": String(t === "toc"), text: "Contents", onclick: () => render("toc") }),
      h("button", { role: "tab", "aria-selected": String(t === "marks"), text: `Bookmarks ${b.bookmarks.length || ""}`.trim(), onclick: () => render("marks") }),
    );
    list.replaceChildren();
    if (t === "toc") {
      const entries = b.toc.length
        ? b.toc
        : b.chapters.map((c, i) => ({ title: c.title || `Chapter ${i + 1}`, chapter: i, depth: 0 }));
      let before = 0;
      const starts = b.chapters.map((c) => {
        const s = before;
        before += c.chars;
        return s;
      });
      for (const e of entries) {
        list.append(
          h(
            "button",
            {
              class: "item" + (e.chapter === chapter ? " on" : ""),
              style: `padding-left:${6 + Math.min(e.depth, 3) * 16}px`,
              onclick: () => {
                closeSheet();
                void showChapter(e.chapter, 0);
              },
            },
            h("span", { class: "grow" }, h("b", { text: e.title })),
            h("span", { class: "num", text: `${Math.round(((starts[e.chapter] ?? 0) / totalChars()) * 100)}%` }),
          ),
        );
      }
    } else {
      if (!b.bookmarks.length) list.append(h("div", { class: "muted", text: "No bookmarks yet. Tap the bookmark icon at the top to mark a page." }));
      for (const m of b.bookmarks) {
        list.append(
          h(
            "div",
            { class: "item" },
            h(
              "button",
              {
                class: "grow",
                style: "text-align:left",
                onclick: () => {
                  closeSheet();
                  void showChapter(m.chapter, m.fraction);
                },
              },
              h("b", { text: m.snippet || chapterName(m.chapter) }),
              h("small", { text: chapterName(m.chapter) }),
            ),
            h("button", {
              class: "icon-btn",
              "aria-label": "Delete bookmark",
              html: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18"/></svg>',
              onclick: async () => {
                book = await api.removeBookmark(b.id, m.id);
                b.bookmarks = book.bookmarks;
                render("marks");
                renderStatus();
              },
            }),
          ),
        );
      }
    }
  };
  render(tab);
  openSheet(h("h2", { text: b.title }), tabs, list);
  setTimeout(() => list.querySelector(".on")?.scrollIntoView({ block: "center" }), 60);
}
$("btn-toc").addEventListener("click", () => contentsSheet());

// Search in the book.
function searchSheet(): void {
  if (!book) return;
  const id = book.id;
  const input = h("input", { type: "search", placeholder: "Search this book", enterkeyhint: "search" });
  const list = h("div", { class: "list" });
  const info = h("p", { text: "" });
  let timer = 0;
  const run = async () => {
    const q = input.value.trim();
    if (q.length < 2) {
      list.replaceChildren();
      info.textContent = "";
      return;
    }
    const hits: Hit[] = await api.search(id, q);
    info.textContent = hits.length >= 200 ? "Showing the first 200 matches" : `${hits.length} match${hits.length === 1 ? "" : "es"}`;
    list.replaceChildren(
      ...hits.map((hit) =>
        h(
          "button",
          {
            class: "item hit",
            onclick: () => {
              closeSheet();
              void showChapter(hit.chapter, { search: q, fraction: hit.fraction });
            },
          },
          h(
            "span",
            { class: "grow" },
            h("b", {}, "…" + hit.before, h("em", { text: hit.matched }), hit.after + "…"),
            h("small", { text: chapterName(hit.chapter) }),
          ),
        ),
      ),
    );
  };
  input.addEventListener("input", () => {
    clearTimeout(timer);
    timer = window.setTimeout(run, 250);
  });
  openSheet(h("h2", { text: "Search" }), input, info, list);
}
$("btn-find").addEventListener("click", () => searchSheet());

// Read aloud.
let queue: HTMLElement[] = [];
let qIndex = 0;
let queued = 0;
let utter: { el: HTMLElement; id: string }[] = [];

function stopListening(): void {
  if (!speaking) return;
  speaking = false;
  void stopSpeaking();
  pager.flow.querySelectorAll(".speaking").forEach((e) => e.classList.remove("speaking"));
  $("btn-listen").classList.remove("on");
  $("listen-text").textContent = "Listen";
  utter = [];
}

async function queueMore(flush: boolean): Promise<void> {
  // Keep about three utterances queued ahead.
  while (speaking && utter.length < 3) {
    if (qIndex >= queue.length) {
      if (!book || chapter >= book.chapters.length - 1) break;
      if (utter.length) break; // wait for this chapter to finish before loading the next
      await showChapter(chapter + 1, 0);
      queue = pager.blocks();
      qIndex = 0;
      flush = false;
      continue;
    }
    const el = queue[qIndex++];
    for (const text of chunks(el.textContent ?? "")) {
      const id = `u${++queued}`;
      utter.push({ el, id });
      try {
        await speak(text, id, flush, book?.language ?? "");
      } catch (e) {
        toast(e instanceof Error ? e.message : String(e), 4000);
        stopListening();
        return;
      }
      flush = false;
    }
  }
  if (speaking && !utter.length) stopListening();
  highlight();
}

function highlight(): void {
  pager.flow.querySelectorAll(".speaking").forEach((e) => e.classList.remove("speaking"));
  const cur = utter[0];
  if (!cur) return;
  cur.el.classList.add("speaking");
  const p = pager.pageOf(cur.el);
  if (p !== pager.page) {
    pager.go(p);
    renderStatus();
    savePosition();
  }
}

setOnDone((id) => {
  const i = utter.findIndex((u) => u.id === id);
  if (i < 0) return;
  utter.splice(0, i + 1);
  void queueMore(false);
});

$("btn-listen").addEventListener("click", () => {
  if (speaking) {
    stopListening();
    return;
  }
  speaking = true;
  $("btn-listen").classList.add("on");
  $("listen-text").textContent = "Stop";
  queue = pager.blocks();
  qIndex = Math.max(0, queue.findIndex((el) => pager.pageOf(el) >= pager.page));
  utter = [];
  $("panel").hidden = true;
  void queueMore(true);
});

// ---- Back button, start -------------------------------------------------------------

window.addEventListener("popstate", () => {
  if (sheetOpen()) {
    closeSheet();
    return;
  }
  if (!$("screen-reader").hidden) void closeReader(true);
});
whenSheetCloses(() => {});
document.addEventListener("visibilitychange", () => {
  if (document.hidden && book) void api.position(book.id, chapter, pager.fraction()).catch(() => {});
});

async function main(): Promise<void> {
  if (!inApp) await import("./fake").then((m) => m.installFakes());
  const params = new URLSearchParams(location.search);
  const theme = params.get("theme");
  if (theme && THEMES.some((t) => t.key === theme)) prefs.theme = theme as Theme;
  await setupChrome("#F0F0EC", false);
  applyTheme();
  await loadLibrary();
  const open = params.get("open");
  if (open) {
    const target = books.find((b) => b.id === open) ?? books[0];
    if (target) await openBook(target.id);
    if (params.has("panel")) $("panel").hidden = false;
    if (params.get("sheet") === "toc") contentsSheet();
    if (params.get("sheet") === "search") {
      searchSheet();
      const input = document.querySelector<HTMLInputElement>("#sheet input");
      if (input) {
        input.value = params.get("q") ?? "salt";
        input.dispatchEvent(new Event("input"));
      }
    }
  }
}

void main();
