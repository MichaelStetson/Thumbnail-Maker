# Auto Thumbnail Maker

The easiest way to make clean Minecraft YouTube thumbnails in the style of **[@AssCheats](https://www.youtube.com/@AssCheats/)**, built in Rust with instant live preview and zero Paint.NET/Photoshop hassle.

![Auto Thumbnail Maker Editor](docs/editor.png)

## Example Thumbnails

| Neon Tri-Glow (`Ctrl+4`) | Sunset Fire | Emerald Ice |
| :---: | :---: | :---: |
| ![Neon Tri-Glow Example](docs/example_neon.jpg) | ![Sunset Fire Example](docs/example_sunset.jpg) | ![Emerald Ice Example](docs/example_emerald.jpg) |

## Features

- **1280x720 YouTube-ready export:** crisp PNG/JPG export in one click (`Ctrl+E`).
- **Fast real-time blur & color controls:** lag-free Gaussian, Zoom, and Radial blur sliders with multi-stage caching, brightness, contrast, saturation, inset border frame, and optional vignette.
- **72+ gradients & glowing text:** 72 curated gradients across 8 categories (with 3-stop Mid color picker & randomizer), unlimited text & image layers, soft outer glow, drop shadow, outline, rotation, and drag-to-position directly on the canvas.
- **Full Paint.NET-style layer system:** live checkerboard miniature layer thumbnails, drag-to-reorder z-order (`Up`/`Down` or `Shift+Click` for Top/Bottom), `F4` Layer Properties modal (with live preview & Cancel revert), right-click layer menu, all 14 Paint.NET blend modes (`Normal`, `Multiply`, `Additive`, `Color Burn`, `Color Dodge`, `Reflect`, `Glow`, `Overlay`, `Difference`, `Negation`, `Lighten`, `Darken`, `Screen`, `Xor`), `0-255` opacity, and toggleable background.
- **Paste or drop anything:** press `Ctrl+V` (supports Windows Clipboard History `Win+V`) or drag & drop `.png`, `.jpg`, `.webp`, or Paint.NET `.pdn` files straight onto the window.
- **One-click style presets:** switch gradient/glow themes instantly (`Ctrl+1` - `Ctrl+8`) or save/load your own JSON templates.
- **Native, lightweight & auto-updating:** fast Rust desktop app (Windows & Linux) with built-in GitHub update prompts + one-click self-update, plus CLI batch mode for automating thumbnails.

## Quick Start

### Option 1: Download Prebuilt Binary (Recommended)
Grab the latest Windows (`AutoThumbnailMaker.exe`) or Linux (`AutoThumbnailMaker-linux-x86_64`) build from **[Releases](https://github.com/MichaelStetson/Thumbnail-Maker/releases/latest)** and run it directly.

### Option 2: Build From Source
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
| Export thumbnail (`1280x720` PNG) | `Ctrl+E` |
| Add new text layer | `Ctrl+Shift+N` |
| Duplicate selected layer | `Ctrl+J` |
| Layer Properties (Blend Mode & Opacity) | `F4` or Double-click layer |
| Quick style presets | `Ctrl+1` - `Ctrl+8` |
| Move text / overlay / background | Drag directly on preview |
| Resize selected layer | Scroll wheel over canvas |

## CLI Mode

```bash
AutoThumbnailMaker.exe --bg screenshot.png --title "My Video" --out thumb.png
```

Run with `--help` for all CLI flags.
