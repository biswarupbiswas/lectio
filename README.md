<p align="center">
  <img src="app-icon.svg" width="120" alt="Lectio logo">
</p>

<h1 align="center">Lectio</h1>

<p align="center">
  <b>New papers in your field every morning, rated and summarised by AI.<br>You pick the ones worth keeping.</b>
</p>

<p align="center">
  <a href="https://github.com/biswarupbiswas/lectio/releases/latest"><img src="https://img.shields.io/github/v/release/biswarupbiswas/lectio?label=version&color=0f8a8a" alt="Latest version"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/biswarupbiswas/lectio?color=0f8a8a" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS-0f8a8a" alt="Linux and macOS">
  <a href="https://github.com/biswarupbiswas/lectio/releases"><img src="https://img.shields.io/github/downloads/biswarupbiswas/lectio/total?color=0f8a8a" alt="Downloads"></a>
</p>

<p align="center">
  <a href="https://github.com/biswarupbiswas/lectio/releases/latest/download/Lectio_universal.dmg"><img src="https://img.shields.io/badge/Download_for-macOS-000000?style=for-the-badge&logo=apple&logoColor=white" alt="Download for macOS" height="40"></a>
  &nbsp;
  <a href="https://github.com/biswarupbiswas/lectio/releases/latest/download/Lectio_amd64.deb"><img src="https://img.shields.io/badge/Download_for-Ubuntu_%2F_Debian-E95420?style=for-the-badge&logo=ubuntu&logoColor=white" alt="Download for Ubuntu and Debian (.deb)" height="40"></a>
</p>
<p align="center">
  <a href="https://github.com/biswarupbiswas/lectio/releases/latest/download/Lectio_x86_64.rpm"><img src="https://img.shields.io/badge/Download_for-Fedora-51A2DA?style=for-the-badge&logo=fedora&logoColor=white" alt="Download for Fedora (.rpm)" height="40"></a>
  &nbsp;
  <a href="https://github.com/biswarupbiswas/lectio/releases/latest/download/Lectio_amd64.AppImage"><img src="https://img.shields.io/badge/Download-AppImage_(any_Linux)-333333?style=for-the-badge&logo=linux&logoColor=white" alt="Download the AppImage for any Linux" height="40"></a>
</p>

<p align="center">
  <sub>Free and open source &nbsp;·&nbsp; Works with <b>Claude</b>, <b>ChatGPT</b> or <b>Gemini</b> (Gemini has a free tier) &nbsp;·&nbsp; Your library stays on your computer</sub>
</p>

<p align="center">
  <a href="#install">Install</a> &nbsp;·&nbsp; <a href="#getting-an-api-key">Get an API key</a> &nbsp;·&nbsp; <a href="#what-it-does">Features</a> &nbsp;·&nbsp; <a href="#build-from-source">Build from source</a>
</p>

---

Every morning Lectio checks **arXiv** and the **journals you follow** for new papers that match your keywords. The AI you choose, with your own API key, rates each one from 0 to 10 for how relevant it is to you and writes a two-sentence summary. You go through them in the **Inbox** and add the good ones to your library and its collections with one click.

| | |
|---|---|
| 🌅 **Daily, by itself** | Runs quietly in the background and checks at the hour you choose. A notification tells you when new papers arrive. |
| 🎯 **Only what matters** | Keyword matching finds candidates, then the AI ranks them, so you read the summaries of a handful of papers, not a hundred abstracts. |
| 📚 **Your library** | Collections, tags, notes, PDFs, BibTeX export, and .bib files kept in sync for LaTeX. |
| 🔄 **On every computer** | Sync your library through Dropbox, Google Drive, OneDrive or iCloud Drive. PDFs stay where they are. |
| 🔒 **Private** | Everything is stored on your computer. Only titles and abstracts of new papers go to the AI you picked. |

## What it does

- **First launch** asks which AI to use (Claude, ChatGPT or Gemini) and for its API key. The key is checked before it is saved, and the model list comes live from the provider. You can also continue without AI, and suggestions are then found by keyword only. After that it asks for your keywords, research area, arXiv categories and journals.
- **Daily check** at an hour you choose: new arXiv preprints in your categories, and new articles in your journals through Crossref, with abstracts from OpenAlex. Papers already in your library or already suggested are skipped. If the computer was off at the check time, the check runs as soon as Lectio is running again.
- **Inbox**: each suggestion shows the AI's rating and summary, why it matched, and links to the abstract and PDF. *Add* puts it in your library, optionally in a default collection and with the PDF downloaded. *Add to…* lets you tick one or more collections, or create a new one on the spot. *Dismiss* can be undone.
- **Library**: list or shelf view, search, starred, unread, added this week, nested collections (drag papers onto them), tags, notes, and BibTeX export. Add papers by DOI or arXiv id, by pasting BibTeX or importing a .bib file, or by dropping PDFs onto the window (the DOI is read from the PDF). PDFs open in your usual PDF viewer.
- **LaTeX**: keep a .bib file in sync with a collection, so `\cite{}` keys are always up to date.
- **Sync across computers**: in Settings → Sync, choose a folder inside Dropbox (Lectio suggests Dropbox/Apps/Lectio) or Google Drive, OneDrive, iCloud Drive, and choose the same folder on your other computers. Each computer writes one small file there and merges the others' every few seconds: papers, tags, collections, notes, the inbox and your interests. The newer change wins, deletions carry over, and a paper added on two computers is kept once. PDFs and API keys are not uploaded. On a new computer, *Use that library* on the first screen sets it up in one step.
- **Background mode** (on by default): Lectio starts at login and stays in the system tray (menu bar on macOS) when you close the window, and sends a desktop notification when new papers arrive.
- **Update notice**: when a new version is released, a bar at the top of the window says so, with a Download button for the right file for your computer and the steps to install it. Your library and settings are kept. Settings → About also has *Check for updates*.

## Getting an API key

Lectio asks for one of these on first launch, and shows the same link and steps there.

| AI | Create your key here | Steps | Cost |
|---|---|---|---|
| **Gemini** (Google) | [aistudio.google.com/app/apikey](https://aistudio.google.com/app/apikey) | Sign in with Google → **Create API key** → copy | **Free tier**, no card needed |
| **Claude** (Anthropic) | [console.anthropic.com/settings/keys](https://console.anthropic.com/settings/keys) | Sign in → **Create Key** → copy; add credit under Billing | Paid, separate from a Claude.ai subscription |
| **ChatGPT** (OpenAI) | [platform.openai.com/api-keys](https://platform.openai.com/api-keys) | Sign in → **Create new secret key** → copy; add credit under Billing | Paid, separate from ChatGPT Plus |

A daily check sends the titles and abstracts of a few dozen new papers, plus the titles of papers you added recently, so with a paid key it costs a few cents a day at most. No key at all? Choose *Continue without AI* and suggestions are found by keyword only. You can switch provider or model at any time in Settings → AI.

Instead of pasting a key, you can set `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` or `GEMINI_API_KEY` (or `GOOGLE_API_KEY`) in the environment Lectio starts from.

## Install

### Linux

Download with the buttons at the top (or from the [Releases page](https://github.com/biswarupbiswas/lectio/releases)), then in a terminal, in the folder you downloaded to:

```bash
# Debian, Ubuntu, Mint, Pop!_OS
sudo apt install ./Lectio_amd64.deb

# Fedora, openSUSE
sudo dnf install ./Lectio_x86_64.rpm

# Anything else: the AppImage needs no installing
chmod +x Lectio_amd64.AppImage && ./Lectio_amd64.AppImage
```

On GNOME, the tray icon needs the *AppIndicator and KStatusNotifierItem Support* extension (Ubuntu ships it already).

### macOS (11 Big Sur or later, Apple silicon and Intel)

Download `Lectio_universal.dmg` with the macOS button at the top, open it, and drag Lectio to Applications. The app is not signed with an Apple developer certificate, so macOS says it "is damaged" or "can't be opened" the first time. Run this once in Terminal, then open Lectio as usual:

```bash
xattr -cr /Applications/Lectio.app
```

## Where things are kept

| What | Linux | macOS |
|---|---|---|
| Library (`library.db` and the `storage` folder of PDFs) | `~/.local/share/lectio/` | `~/Library/Application Support/lectio/` |
| API keys (`anthropic-key`, `openai-key`, `gemini-key`, readable only by you) | `~/.config/lectio/` | `~/Library/Application Support/lectio/` |

Back up the library folder to keep your papers. Settings → About shows both paths and opens the library folder.

What leaves your computer: requests to arXiv, Crossref and OpenAlex, a check with GitHub for new versions of Lectio, and the titles and abstracts of new papers (plus titles of recently added papers) to the AI provider you chose. Your notes, PDFs and collections stay local.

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
| `src-tauri/src/sync.rs` | Sync through a shared folder: each computer's file, merging, deletions |
| `src-tauri/src/lib.rs` | Commands for the UI, tray, notifications, background scheduling, .bib sync |
| `src/ui/Welcome.tsx` | First-run setup |
| `src/ui/Inbox.tsx` | The suggestions inbox |

## License

[MIT](LICENSE)
