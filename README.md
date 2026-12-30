<div align="center">
  <img src="assets/logo-3d.svg" alt="Saystroke Logo" width="108" />

  <h1>Saystroke</h1>

  <p>
    <strong>Fast, privacy-first voice-to-text for desktop native Rust UI over the open-source <a href="https://github.com/cjpais/Handy">Handy</a> backend.</strong>
  </p>

  <p>
    <a href="https://github.com/MAXglitchop/Saystroke/releases/latest"><img src="https://img.shields.io/badge/Download-v0.10.3%20Windows%20x64-a982d6.svg" alt="Download v0.10.3" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-7d53a6.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/Rust-eframe%20%2F%20egui-272420.svg" alt="Native Rust UI" />
    <img src="https://img.shields.io/badge/Backend-Handy-7d53a6.svg" alt="Handy Backend" />
    <img src="https://img.shields.io/badge/Platform-Windows%20x64%20%7C%20macOS%20%7C%20Linux-272420.svg" alt="Platforms" />
  </p>

  <p>
    <img src="assets/Saystroke_Demo.gif" alt="Saystroke feature walkthrough and animated Flow Bar" width="800" />
    <br />
    <sub><strong>24s walkthrough preview (auto-playing)</strong> · <a href="https://github.com/MAXglitchop/Saystroke/raw/main/assets/Saystroke_Showcase.mp4"><strong>Download full 60s HD video (MP4 · 1280×720 · 30 fps · 2.2 MB)</strong></a></sub>
  </p>
</div>

---

## Overview

**Saystroke** is an open-source desktop dictation app designed for speed, visual polish, and control over your data. Press your shortcut, speak, and watch cleaned, formatted text land straight into the focused app.

It combines a **custom native Rust desktop UI** (`eframe`/`egui` + Win32 layered floating Flow Bar, with **zero WebView2 / JavaScript runtime**) with the proven, open-source **[Handy](https://github.com/cjpais/Handy) backend** powering audio capture, Silero VAD, local inference via `transcribe-cpp`, cloud STT/LLM pipelines, global hotkeys, SQLite storage, and clipboard/paste automation.

### Download

Grab the latest Windows x64 installer from the **[Releases page](https://github.com/MAXglitchop/Saystroke/releases/latest)** (`Saystroke_0.10.3_x64-setup.exe`).

---

## Features

- **Native Rust UI, Zero WebView:** Fast startup, crisp typography (`EB Garamond`, `Figtree`, `JetBrains Mono`), and **0% idle CPU** when tucked into the Windows system tray.
- **Floating Flow Bar:** Minimal always-on pill with five real-time states:
  - **Resting** · compact edge pill
  - **Listening** · live mic-reactive waveform and exact Saystroke wave mark
  - **Polishing** · animated iridescent border while AI cleans your transcript
  - **Live Preview** · streaming word-by-word text before pasting
  - **Smart Transcript Card** · if you switch apps mid-dictation, drag & drop or copy your transcript instead of pasting into the wrong window
- **Local Offline + Cloud Speech Models**
  - **Local (`transcribe-cpp`):** Whisper, Parakeet, and Nemotron GGUF/ggml models with GPU acceleration (**Vulkan** on Windows/Linux, **Metal** on Apple Silicon) or CPU fallback.
  - **Cloud (BYO API Keys):** Google Gemini (including Live), AssemblyAI, OpenAI, Groq, Deepgram, Mistral, ElevenLabs, Cartesia, Cohere, Fireworks, Sarvam, and more.
- **AI Style & Post-Processing:** Editable writing-style prompts remove filler words, fix punctuation, and format output using your chosen LLM provider, with pre-warmed connections to lower latency.
- **Privacy-First History & Local Tracker:** Choose full history, time-limited retention, or **zero-history mode** (keeps voice files and transcripts off disk) while local stats still track streaks, speaking pace, words dictated, time saved, and top apps.
- **Custom Dictionary:** Teach names, acronyms, and domain terms with fuzzy matching.
- **Editorial Dark & Cream Light Themes:** Matching three-step depth across warm Obsidian Dark (`#161513 → #1E1C19 → #272420`) and warm Cream Light (`#EAE1D1 → #F3EDE1 → #FAF5EA`) modes.

---

## Screenshots

### Floating Flow Bar States
<p align="center">
  <img src="assets/preview-flowbar.png" alt="Saystroke Floating Flow Bar States" width="100%" />
</p>

### Obsidian Dark & Cream Light Themes
<table>
  <tr>
    <td width="50%">
      <img src="assets/preview-home-dark.png" alt="Saystroke Home Tracker - Dark Mode" />
    </td>
    <td width="50%">
      <img src="assets/preview-home-light.png" alt="Saystroke Home Tracker - Cream Light Mode" />
    </td>
  </tr>
</table>

### Cloud & Local Models
<p align="center">
  <img src="assets/preview-models-cloud.png" alt="Saystroke Cloud Speech API Providers" width="88%" />
</p>

---

## Architecture & Attribution

Saystroke is built directly on top of the **[Handy](https://github.com/cjpais/Handy)** open-source backend (MIT License, Copyright © 2025 CJ Pais):

- **Handy Backend (`src-tauri/src/`):** Audio recording (`handy-recorder`), voice activity detection (`earshot` / Silero VAD), local speech recognition (`transcribe-cpp` / `ggml`), model downloads (`hf-hub`), SQLite history & migrations, global shortcuts (`handy-keys` / `rdev`), clipboard & paste injection (`enigo`), file transcription (`symphonia` + `libopus`), and Tauri runtime integration.
- **Saystroke Native UI & Additions (`src-tauri/src/ui/`, `src-tauri/src/stats.rs`, `src-tauri/src/stt_client.rs`, `src-tauri/src/stt_live.rs`, `src-tauri/src/insertion_guard.rs`):** Native `eframe`/`egui` Hub, Win32 layered Flow Bar with Smart Transcript Card drag-and-drop, streaming/cloud STT clients, local stats tracker compatible with no-history mode, warm Obsidian/Cream themes, and Saystroke branding & icons.

> Saystroke uses its own branding, icons, and vector logo. It is an independent project built on Handy's MIT-licensed source code and is not affiliated with or endorsed by Handy.

---

## Repository Contents

Only the files required to build Saystroke (plus README media) are included:

```text
.
├── .cargo/config.toml         # Static BLAS build config for transcribe-cpp on Linux
├── .gitattributes             # Preserves catalog.json line endings
├── LICENSE                    # MIT License (retaining upstream Handy notice)
├── README.md
├── assets/                    # Showcase video, logo SVG, and screenshots
├── native-ui-dist/index.html  # Minimal placeholder referenced by Tauri config
├── src/i18n/locales/          # Locale JSONs read by build.rs for tray translations
└── src-tauri/
    ├── Cargo.toml / Cargo.lock
    ├── build.rs               # Generates tray translations & stages runtime libs
    ├── tauri.conf.json        # App & bundle configuration
    ├── tauri.windows.conf.json
    ├── capabilities/          # Tauri capability permissions
    ├── icons/                 # Saystroke desktop icons (.ico, .icns, PNGs)
    ├── nsis/installer.nsi     # Windows NSIS installer template
    ├── resources/             # Fonts, Silero VAD model, sounds, logos, tray & provider icons
    ├── swift/                 # macOS Apple Intelligence bridge
    ├── src/                   # Handy backend + native Rust Saystroke UI
    └── tests/                 # Rust integration tests
```

---

## Building from Source

Saystroke compiles directly with Rust and Cargo. **No Node.js, Bun, or WebView frontend build step is required.**

### Prerequisites

- **Rust** (stable toolchain)
- **CMake** and a C/C++ compiler (for `transcribe-cpp` / `ggml` and `libopus`)
- **Windows (x64, primary tested target):**
  - Visual Studio Build Tools 2022 (C++ Desktop workload)
  - [Vulkan SDK](https://vulkan.lunarg.com/) + `SPIRV-Headers` (for GPU-accelerated local inference)
  - NSIS (optional, automatically used by `tauri build` to produce the Windows installer)
- **macOS:** Xcode / Command Line Tools (Metal is linked statically on Apple Silicon)
- **Linux:** `libgtk-layer-shell-dev`, `libasound2-dev`, `libx11-dev`, `libxtst-dev`, `libxrandr-dev`, `libappindicator3-dev`, `librsvg2-dev`, `libssl-dev`, and Vulkan SDK/headers

### Compile & Run

```bash
git clone https://github.com/MAXglitchop/Saystroke.git
cd Saystroke/src-tauri

# Run unit tests
cargo test --lib

# Build and run in release mode
cargo build --release
cargo run --release
```

### Build a Desktop Installer (Optional)

Using the [Tauri CLI](https://v2.tauri.app/reference/cli/):

```bash
cd Saystroke/src-tauri
cargo install tauri-cli --version "^2" --locked
cargo tauri build
```

On Windows x64, this produces the NSIS installer under `src-tauri/target/release/bundle/nsis/`.

> **Note:** On Windows, set `HANDY_VC_REDIST_DIRS` (pointing to your VS CRT & OpenMP redist folders) before building an installer if you want `build.rs` to bundle VC++ runtime DLLs app-local next to `saystroke.exe`.

---

## CLI Flags

```text
saystroke --toggle-transcription   # Toggle dictation recording on/off
saystroke --toggle-post-process    # Toggle dictation with AI post-processing
saystroke --cancel                 # Cancel the active recording
saystroke --start-hidden           # Launch tucked in the system tray
saystroke --no-tray                # Launch without a tray icon
saystroke --debug                  # Enable verbose debug logging
saystroke --list-devices           # List detected compute devices (Vulkan/Metal/CPU)
saystroke --list-models            # List available speech models
saystroke --transcribe-file <PATH> # Transcribe an audio file headlessly
```

---

## License

Licensed under the **MIT License**. See [LICENSE](LICENSE) for full details.

Upstream backend code: **Copyright (c) 2025 CJ Pais ([Handy](https://github.com/cjpais/Handy))**.
