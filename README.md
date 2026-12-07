# Auto Thumbnail Maker

The easiest way to make clean Minecraft YouTube thumbnails in the style of **[@AssCheats](https://www.youtube.com/@AssCheats/)** — built in Rust, instant live preview, zero Paint.NET/Photoshop hassle.

## Features

- **1280×720 YouTube-ready export** — crisp PNG/JPG export in one click (`Ctrl+E`).
- **Instant background blur & color controls** — smooth Gaussian blur, brightness, contrast, saturation, and optional vignette.
- **Gradient & glowing text** — multi-line title & subtitle with customizable top-to-bottom color gradients, soft outer glow, drop shadow, stroke, rotation, and drag-to-position directly on the canvas.
- **Paste or drop anything** — press `Ctrl+V` (supports Windows Clipboard History `Win+V`) or drag & drop `.png`, `.jpg`, `.webp`, or Paint.NET `.pdn` files straight onto the window.
- **One-click style presets** — switch gradient/glow themes instantly (`Ctrl+1`–`Ctrl+5`) or save/load your own JSON templates.
- **Native & lightweight** — fast Rust desktop app (Windows & Linux) + CLI batch mode for automating thumbnails.

## Quick Start

### Option 1 — Download Prebuilt Binary (Recommended)
Grab the latest Windows (`AutoThumbnailMaker.exe`) or Linux (`AutoThumbnailMaker-linux-x86_64`) build from **[Releases](https://github.com/MichaelStetson/Thumbnail-Maker/releases/latest)** and run it directly.

### Option 2 — Build From Source
Requires [Rust](https://rustup.rs/):

```bash
git clone https://github.com/MichaelStetson/Thumbnail-Maker.git
cd Thumbnail-Maker
cargo build --release
```

The compiled executable will be at `target/release/thumbnail-maker.exe` (or `target/release/thumbnail-maker` on Linux).

## Controls & Shortcuts

| Action | Shortcut |
| --- | --- |
| Paste image from clipboard (`Win+V` supported) | `Ctrl+V` |
| Open background image / `.pdn` | `Ctrl+O` |
| Export thumbnail (`1280×720` PNG) | `Ctrl+E` |
| Quick style presets | `Ctrl+1` – `Ctrl+5` |
| Move text / badge | Drag directly on preview |
| Resize text | Scroll wheel over canvas |

## CLI Mode

```bash
AutoThumbnailMaker.exe --bg screenshot.png --title "My Video" --out thumb.png
```

Run with `--help` for all CLI flags.
