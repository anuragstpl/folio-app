// Turns a chapter of HTML into pages with CSS columns, and keeps track of the page.

const PAD = 28; // side margin of the text, px

export class Pager {
  page = 0;
  pages = 1;
  private w = 300;

  constructor(
    private box: HTMLElement,
    public flow: HTMLElement,
  ) {}

  /** Sizes the columns to the screen. Call after the box changes size. */
  layout(): void {
    const rect = this.box.getBoundingClientRect();
    this.w = Math.max(200, Math.floor(rect.width - PAD * 2));
    const s = this.flow.style;
    s.marginLeft = `${PAD}px`;
    s.marginRight = `${PAD}px`;
    s.width = `${this.w}px`;
    s.columnWidth = `${this.w}px`;
    s.columnGap = `${PAD * 2}px`;
  }

  private step(): number {
    return this.w + PAD * 2;
  }

  /** Replaces the chapter; `fixImg` maps an image's src to a loadable URL. */
  async setHTML(html: string, fixImg: (src: string) => string): Promise<void> {
    const tpl = document.createElement("template");
    tpl.innerHTML = html;
    tpl.content.querySelectorAll("img").forEach((img) => {
      const src = img.getAttribute("src") ?? "";
      img.setAttribute("src", fixImg(src));
      img.setAttribute("loading", "eager");
      img.setAttribute("decoding", "async");
    });
    this.flow.classList.add("instant");
    this.flow.replaceChildren(tpl.content);
    this.layout();
    // Images change the page count once they have a size.
    const imgs = [...this.flow.querySelectorAll("img")];
    await Promise.race([
      Promise.all(
        imgs.map((i) =>
          i.complete
            ? null
            : new Promise((r) => {
                i.addEventListener("load", r, { once: true });
                i.addEventListener("error", r, { once: true });
              }),
        ),
      ),
      new Promise((r) => setTimeout(r, 1500)),
    ]);
    this.measure();
  }

  measure(): void {
    const total = this.flow.scrollWidth;
    this.pages = Math.max(1, Math.ceil((total + PAD * 2 - 4) / this.step()));
    if (this.page >= this.pages) this.page = this.pages - 1;
  }

  go(page: number, instant = false): void {
    this.page = Math.max(0, Math.min(this.pages - 1, page));
    this.flow.classList.toggle("instant", instant);
    this.flow.style.transform = `translateX(${-this.page * this.step()}px)`;
    if (instant) requestAnimationFrame(() => this.flow.classList.remove("instant"));
  }

  /** Where the current page starts, 0..1 through the chapter. */
  fraction(): number {
    return this.pages <= 1 ? 0 : this.page / this.pages;
  }

  pageForFraction(f: number): number {
    return Math.min(this.pages - 1, Math.max(0, Math.floor(f * this.pages + 1e-6)));
  }

  /** The page an element starts on. */
  pageOf(el: Element): number {
    const fr = this.flow.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    const x = r.left - fr.left; // flow's rect already includes the translation
    return Math.max(0, Math.min(this.pages - 1, Math.floor((x + 2) / this.step())));
  }

  /** Text at the top of the current page, for bookmarks. */
  snippet(): string {
    for (const el of this.blocks()) {
      if (this.pageOf(el) === this.page) {
        const t = (el.textContent ?? "").replace(/\s+/g, " ").trim();
        if (t) return t.length > 110 ? t.slice(0, 107) + "…" : t;
      }
    }
    return "";
  }

  /** Paragraph-like blocks in reading order (innermost only). */
  blocks(): HTMLElement[] {
    const sel = "p, h1, h2, h3, h4, h5, h6, li, blockquote, figcaption, dt, dd, pre, td";
    const all = [...this.flow.querySelectorAll<HTMLElement>(sel)];
    const leaf = all.filter((e) => !e.querySelector(sel));
    return leaf.length ? leaf : [this.flow];
  }

  /** Wraps the occurrence of `query` nearest to `fraction` in a highlight and returns it. */
  markNear(query: string, fraction: number): HTMLElement | null {
    this.flow.querySelectorAll("mark.hit").forEach((m) => m.replaceWith(...m.childNodes));
    const q = query.trim().toLowerCase();
    if (q.length < 2) return null;
    const walker = document.createTreeWalker(this.flow, NodeFilter.SHOW_TEXT);
    const nodes: { node: Text; start: number }[] = [];
    let total = 0;
    let n: Node | null;
    while ((n = walker.nextNode())) {
      nodes.push({ node: n as Text, start: total });
      total += (n as Text).data.length;
    }
    const target = fraction * total;
    let best: { node: Text; at: number; dist: number } | null = null;
    for (const { node, start } of nodes) {
      const low = node.data.toLowerCase();
      let i = low.indexOf(q);
      while (i >= 0) {
        const dist = Math.abs(start + i - target);
        if (!best || dist < best.dist) best = { node, at: i, dist };
        i = low.indexOf(q, i + q.length);
      }
    }
    if (!best) return null;
    const range = document.createRange();
    range.setStart(best.node, best.at);
    range.setEnd(best.node, best.at + q.length);
    const mark = document.createElement("mark");
    mark.className = "hit";
    range.surroundContents(mark);
    return mark;
  }
}
