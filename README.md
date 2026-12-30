<div align="center">
  <img src="assets/logo-3d.svg" alt="Saystroke Logo" width="108" />

  <h1>Saystroke</h1>

  <p>
    <strong>Fast, privacy-first voice-to-text for Windows with a native Rust UI.</strong>
  </p>

  <p>
    <a href="https://github.com/MAXglitchop/Saystroke/releases/latest"><img src="https://img.shields.io/badge/Download-v0.10.5%20Windows%20x64-a982d6.svg" alt="Download v0.10.5" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-7d53a6.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/Rust-eframe%20%2F%20egui-272420.svg" alt="Native Rust UI" />
    <img src="https://img.shields.io/badge/Platform-Windows%20x64-272420.svg" alt="Platform: Windows x64" />
  </p>

  <p>
    <img src="assets/Saystroke_Demo.gif" alt="Saystroke feature walkthrough and animated Flow Bar" width="800" />
    <br />
    <sub><strong>24s walkthrough preview (auto-playing)</strong> · <a href="https://github.com/MAXglitchop/Saystroke/raw/main/assets/Saystroke_Showcase.mp4"><strong>Download full 60s HD video (MP4 · 1280×720 · 30 fps · 2.2 MB)</strong></a></sub>
  </p>
</div>

---

## Overview

**Saystroke** is an open-source dictation app for **Windows** designed for speed, visual polish, and control over your data. Press your shortcut, speak, and watch cleaned, formatted text land straight into the focused app.

It combines a **custom native Rust Windows UI** (`eframe`/`egui` + Win32 layered floating Flow Bar, with **zero WebView2 / JavaScript runtime**) with a Rust audio and transcription engine powering microphone capture, Silero VAD, local inference via `transcribe-cpp`, cloud STT/LLM pipelines, global hotkeys, SQLite storage, and clipboard/paste automation.

---

## Why Use Saystroke?

- **Pure Rust, zero WebView bloat:** No Electron or WebView2 runtime. Fast startup, a compact ~18 MB installer, and **0% idle CPU** when tucked into the system tray.
- **No subscription lock-in:** Use free offline local models on your own GPU (Vulkan) or CPU, or plug in your own API keys for cloud speech models and LLMs.
- **Fast dictation pipeline:** Pre-warmed STT and LLM connections, live streaming preview, and low-latency native rendering keep response times snappy.
- **Never lose a note:** The **Smart Transcript Card** catches switched apps, minimized/Desktop states, static browser pages, and elevated (Admin) apps so you can drag & drop or copy instead of pasting into nowhere.
- **Real privacy control:** Optional **zero-history mode** keeps voice recordings and transcript text off disk while local stats still track streaks, speaking pace, words dictated, time saved, and top apps.
- **Clean, calm design:** Warm Obsidian Dark and Cream Light themes, crisp typography (`EB Garamond`, `Figtree`, `JetBrains Mono`), and a floating Flow Bar with live waveform feedback.

---

## How to Install (Windows x64)

### 1. Download the Installer
Go to the **[Releases page](https://github.com/MAXglitchop/Saystroke/releases/latest)** and download **`Saystroke_0.10.5_x64-setup.exe`** (~18 MB).

### 2. Run Setup
- If you already have an older version of Saystroke running, **quit it from the system tray icon first**.
- Double-click `Saystroke_0.10.5_x64-setup.exe` and follow the installer prompts.
- *SmartScreen note:* Because this build is locally packaged and unsigned, Windows may show **"Windows protected your PC"**. Click **More info**, then click **Run anyway** to continue (you can verify the file SHA-256 checksum on the Releases page first).

### 3. Launch & Grant Microphone Access
- Open **Saystroke** from the Start menu or desktop shortcut.
- Allow microphone access if Windows asks for permission.

### 4. Pick a Speech Model
Choose either **Offline Local** or **Cloud API**:
- **Local (no API key needed):** Open **Models > All**, pick a model (for example Parakeet or Nemotron), and click **Download**. Local inference runs on Vulkan GPU or CPU automatically.
- **Cloud (bring your own API key):** Open **Models > Your API Keys**, click **+ Add Provider**, paste your API key (Google Gemini, AssemblyAI, OpenAI, Groq, Deepgram, etc.), select your preferred **Language**, and run the connection test.

### 5. Optional: Turn On AI Style Polishing
- Open **Style > Provider**, add your preferred LLM provider and API key, and test the connection.
- Toggle **Enabled** on, then pick or edit a prompt under **Style > Prompts** to remove filler words and polish punctuation automatically.

### 6. Start Dictating
- Click into any text box and press your dictation shortcut (default `Ctrl + Alt`, customizable under **Settings > General & Flow Bar**).
- Speak naturally, then release (Push-to-Talk) or press again (Toggle mode) to insert the cleaned text.
- If no text field is active or you switch apps mid-dictation, the **Smart Transcript Card** opens so you can drag & drop or copy your transcript safely.

### 7. Optional: Enable Zero-History Privacy Mode
- Open **Settings > Advanced > Recording Retention** and choose **Don't Save** to keep voice files and transcripts off disk while keeping local usage stats.

---

## Features

- **Native Rust UI, Zero WebView:** Fast startup, crisp typography (`EB Garamond`, `Figtree`, `JetBrains Mono`), and **0% idle CPU** when tucked into the Windows system tray.
- **Floating Flow Bar:** Minimal always-on pill with five real-time states:
  - **Resting** · compact edge pill
  - **Listening** · live mic-reactive waveform and exact Saystroke wave mark
  - **Polishing** · animated iridescent border while AI cleans your transcript
  - **Live Preview** · streaming word-by-word text before pasting
  - **Smart Transcript Card** · if you switch apps mid-dictation, leave focus on the Desktop, click a static page, or target an Admin app, drag & drop or copy your transcript safely
- **Local Offline + Cloud Speech Models**
  - **Local (`transcribe-cpp`):** Whisper, Parakeet, and Nemotron GGUF/ggml models with GPU acceleration (**Vulkan**) or CPU fallback.
  - **Cloud (BYO API Keys):** Google Gemini (including Live), AssemblyAI (`sync`, `dictation`, and `batch`), OpenAI, Groq, Deepgram, Mistral, ElevenLabs, Cartesia, Cohere, Fireworks, Sarvam, Alibaba Cloud, Vercel AI Gateway, Straico, xAI, and more.
- **AI Style & Post-Processing:** Editable writing-style prompts remove filler words, fix punctuation, and format output using your chosen LLM provider, with pre-warmed connections to lower latency.
- **Privacy-First History & Local Tracker:** Choose full history, time-limited retention, or **zero-history mode** while local stats still track streaks, speaking pace, words dictated, time saved, and top apps.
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

## Architecture

- **Audio & Transcription Engine (`src-tauri/src/`):** Microphone capture (`handy-recorder`), voice activity detection (`earshot` / Silero VAD), local speech recognition (`transcribe-cpp` / `ggml`), model downloads (`hf-hub`), SQLite history & migrations, global shortcuts (`handy-keys` / `rdev`), clipboard & paste injection (`enigo`), file transcription (`symphonia` + `libopus`), and Tauri runtime integration.
- **Native UI & Core Features (`src-tauri/src/ui/`, `src-tauri/src/stats.rs`, `src-tauri/src/stt_client.rs`, `src-tauri/src/stt_live.rs`, `src-tauri/src/insertion_guard.rs`):** Native `eframe`/`egui` Hub, Win32 layered Flow Bar with Smart Transcript Card drag-and-drop, streaming/cloud STT clients, local stats tracker compatible with no-history mode, warm Obsidian/Cream themes, and Saystroke branding & icons.

---

## Repository Contents

Only the files required to build Saystroke (plus README media) are included:

```text
.
├── .cargo/config.toml         # Build config for transcribe-cpp
├── .gitattributes             # Preserves catalog.json line endings
├── LICENSE                    # MIT License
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
    ├── swift/                 # Unused on Windows
    ├── src/                   # Core engine + native Rust Saystroke UI
    └── tests/                 # Rust integration tests
```

---

## Building from Source

Saystroke compiles directly with Rust and Cargo. **No Node.js, Bun, or WebView frontend build step is required.**

### Prerequisites

- **Windows x64** (macOS and Linux are not currently supported)
- **Rust** (stable toolchain)
- **CMake** and a C/C++ compiler (for `transcribe-cpp` / `ggml` and `libopus`)
- Visual Studio Build Tools 2022 (C++ Desktop workload)
- [Vulkan SDK](https://vulkan.lunarg.com/) + `SPIRV-Headers` (for GPU-accelerated local inference)
- NSIS (optional, automatically used by `tauri build` to produce the Windows installer)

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

This produces the NSIS installer under `src-tauri/target/release/bundle/nsis/`.

> **Note:** Set `HANDY_VC_REDIST_DIRS` (pointing to your VS CRT & OpenMP redist folders) before building an installer if you want `build.rs` to bundle VC++ runtime DLLs app-local next to `saystroke.exe`.

---

## CLI Flags

```text
saystroke --toggle-transcription   # Toggle dictation recording on/off
saystroke --toggle-post-process    # Toggle dictation with AI post-processing
saystroke --cancel                 # Cancel the active recording
saystroke --start-hidden           # Launch tucked in the system tray
saystroke --no-tray                # Launch without a tray icon
saystroke --debug                  # Enable verbose debug logging
saystroke --list-devices           # List detected compute devices (Vulkan/CPU)
saystroke --list-models            # List available speech models
saystroke --transcribe-file <PATH> # Transcribe an audio file headlessly
```

---

## License

Licensed under the **MIT License**. See [LICENSE](LICENSE) for full terms and copyright notices.
