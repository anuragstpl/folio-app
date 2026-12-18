# Folio

A calm ebook reader for EPUB and TXT books. Books are copied into the app once, so the
whole library opens offline and instantly; your place is saved on every page turn. Four
themes (White, Sepia, Dark, E-ink), adjustable text size, contents, bookmarks, search in
the book and read aloud with the phone's own voice. Free, with one banner ad.

Built with [Tauri 2](https://tauri.app): a Rust core shared by Android and iOS, and an
HTML/TypeScript interface.

## What it fixes

The 1-star reviews of popular paid readers keep coming back to the same things, so:

- **Lost place**: the position is saved on every page and by chapter, so it survives text
  size changes and updates.
- **Slow or failing imports**: books are parsed once in Rust; damaged files get a clear message.
- **Clutter**: one clean library with "continue reading", no store, no account.

## Layout

| Path | What |
| --- | --- |
| `crates/folio-core` | EPUB 2/3 and TXT import, HTML sanitiser, search, library store (with tests) |
| `src-tauri` | App commands: import, chapters, positions, bookmarks, search |
| `plugins/mobilekit` | Native bits: AdMob banner, system bars, keep-awake, read aloud (Kotlin + Swift) |
| `src` | Screens: library and reader (CSS-column pagination) |
| `branding` | Icon, feature graphic, store screenshots |

## Build

```sh
npm ci
cargo test --manifest-path crates/folio-core/Cargo.toml
npm run dev                                   # screens in a browser, with a demo library (?demo)
npm run tauri android build -- --apk --debug   # test APK
```

CI builds a debug APK on every push to `main` (Releases → "Test build"), an iOS simulator
build, and on the `release` branch an unsigned Play bundle (`release-artifacts` branch).

Privacy policy: [PRIVACY.md](PRIVACY.md).
