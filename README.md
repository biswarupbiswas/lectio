# Lectio

Daily paper suggestions for researchers, on Linux and macOS. Every morning Lectio checks arXiv and the journals you follow for new papers that match your keywords. Claude, ChatGPT or Gemini (your choice, with your own API key) rates each one for relevance and writes a two-sentence summary. You go through them in the Inbox and add the good ones to your library and its collections with one click.

It works like the paper side of Folio, without Folio's project tracker or PDF reader.

## What it does

- **First launch** asks which AI to use (Claude, ChatGPT or Gemini) and for its API key. The key is checked before it is saved, and the model list comes live from the provider. You can also continue without AI, and suggestions are then found by keyword only. After that it asks for your keywords, research area, arXiv categories and journals.
- **Daily check** at an hour you choose: new arXiv preprints in your categories, and new articles in your journals through Crossref, with abstracts from OpenAlex. Papers already in your library or already suggested are skipped. If the computer was off at the check time, the check runs as soon as Lectio is running again.
- **Inbox**: each suggestion shows the AI's rating and summary, why it matched, and links to the abstract and PDF. *Add* puts it in your library, optionally in a default collection and with the PDF downloaded. *Add to…* lets you tick one or more collections, or create a new one on the spot. *Dismiss* can be undone.
- **Library**: list or shelf view, search, starred, unread, added this week, nested collections (drag papers onto them), tags, notes, and BibTeX export. Add papers by DOI or arXiv id, by pasting BibTeX or importing a .bib file, or by dropping PDFs onto the window (the DOI is read from the PDF). PDFs open in your usual PDF viewer.
- **LaTeX**: keep a .bib file in sync with a collection, so `\cite{}` keys are always up to date.
- **Background mode** (on by default): Lectio starts at login and stays in the system tray (menu bar on macOS) when you close the window, and sends a desktop notification when new papers arrive.

## Getting an API key

| AI | Where | Notes |
|---|---|---|
| Claude | [console.anthropic.com](https://console.anthropic.com/settings/keys) | Billed separately from a Claude.ai subscription |
| ChatGPT | [platform.openai.com/api-keys](https://platform.openai.com/api-keys) | Billed separately from ChatGPT Plus |
| Gemini | [aistudio.google.com/app/apikey](https://aistudio.google.com/app/apikey) | Has a free tier |

A daily check sends the titles and abstracts of a few dozen new papers, plus the titles of papers you added recently, so it costs very little. You can switch provider or model at any time in Settings → AI.

Instead of pasting a key, you can set `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` or `GEMINI_API_KEY` (or `GOOGLE_API_KEY`) in the environment Lectio starts from.

## Install

### Linux

Download the package for your system from the [Releases page](https://github.com/biswarupbiswas/lectio/releases), then:

```bash
# Debian, Ubuntu, Mint, Pop!_OS
sudo apt install ./Lectio_0.1.0_amd64.deb

# Fedora, openSUSE
sudo dnf install ./Lectio-0.1.0-1.x86_64.rpm

# Anything else: the AppImage needs no installing
chmod +x Lectio_0.1.0_amd64.AppImage && ./Lectio_0.1.0_amd64.AppImage
```

On GNOME, the tray icon needs the *AppIndicator and KStatusNotifierItem Support* extension (Ubuntu ships it already).

### macOS (11 Big Sur or later, Apple silicon and Intel)

Open the `.dmg` and drag Lectio to Applications. The app is not signed with an Apple developer certificate, so macOS says it "is damaged" or "can't be opened" the first time. Run this once in Terminal, then open Lectio as usual:

```bash
xattr -cr /Applications/Lectio.app
```

## Where things are kept

| What | Linux | macOS |
|---|---|---|
| Library (`library.db` and the `storage` folder of PDFs) | `~/.local/share/lectio/` | `~/Library/Application Support/lectio/` |
| API keys (`anthropic-key`, `openai-key`, `gemini-key`, readable only by you) | `~/.config/lectio/` | `~/Library/Application Support/lectio/` |

Back up the library folder to keep your papers. Settings → About shows both paths and opens the library folder.

What leaves your computer: requests to arXiv, Crossref and OpenAlex, and the titles and abstracts of new papers (plus titles of recently added papers) to the AI provider you chose. Your notes, PDFs and collections stay local.

## Build from source

You need Node 20+ and Rust (stable). On Linux, also the WebKitGTK and tray libraries:

```bash
# Debian/Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf
# Fedora
sudo dnf install webkit2gtk4.1-devel libappindicator-gtk3-devel librsvg2-devel
```

On macOS, the Xcode command line tools (`xcode-select --install`) are enough.

```bash
npm install
npm run app:dev      # run with hot reload
npm run app:build    # .deb, .rpm and .AppImage on Linux; .app and .dmg on macOS
```

Packages are written to `src-tauri/target/release/bundle/`. macOS packages can only be built on a Mac. The workflow in `.github/workflows/release.yml` builds both Linux and macOS (universal) packages on GitHub when you push a tag such as `v0.1.0`, and attaches them to a draft release.

Tests:

```bash
npm test                                       # frontend
cargo test --manifest-path src-tauri/Cargo.toml  # backend
cargo test --manifest-path src-tauri/Cargo.toml -- --ignored   # live checks against arXiv and Crossref
```

## How it works

| File | What it does |
|---|---|
| `src-tauri/src/ai.rs` | Claude (Messages API), ChatGPT (Responses API) and Gemini (generateContent), each asked for JSON that matches a schema; model lists; keys |
| `src-tauri/src/digest.rs` | The daily check: fetch, keyword match, skip duplicates, rate in batches of 25 |
| `src-tauri/src/sources.rs` | arXiv, Crossref and OpenAlex clients, DOI and arXiv lookups, journal search |
| `src-tauri/src/db.rs` | SQLite library: items, collections, tags, notes, attachments, suggestions, settings |
| `src-tauri/src/lib.rs` | Commands for the UI, tray, notifications, background scheduling, .bib sync |
| `src/ui/Welcome.tsx` | First-run setup |
| `src/ui/Inbox.tsx` | The suggestions inbox |

## License

[MIT](LICENSE)
