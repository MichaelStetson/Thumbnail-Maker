# Auto Thumbnail Maker

The easiest way to make clean Minecraft YouTube thumbnails in the style of **[@AssCheats](https://www.youtube.com/@AssCheats/)** (plus 3D SMP / storytelling, VS battles, clickbait arrows, and montage styles), built in Rust with instant live preview and zero Paint.NET/Photoshop hassle.

![Auto Thumbnail Maker Editor](docs/editor_v2.png)

## Example Thumbnails

| 3D SMP / Story (`smp_3d`) | VS Battle Split (`vs_battle`) | Viral Arrow Pop (`viral_arrow`) |
| :---: | :---: | :---: |
| ![3D SMP Story Example](docs/example_smp_3d.jpg) | ![VS Battle Example](docs/example_vs_battle.jpg) | ![Viral Arrow Example](docs/example_viral_arrow.jpg) |

| Neon Tri-Glow (`Ctrl+4`) | Sunset Fire | Emerald Ice |
| :---: | :---: | :---: |
| ![Neon Tri-Glow Example](docs/example_neon.jpg) | ![Sunset Fire Example](docs/example_sunset.jpg) | ![Emerald Ice Example](docs/example_emerald.jpg) |

## Features

- **12 categorized thumbnail styles:** pick from `3D SMP / Story`, `Paint.NET Classic`, `3D Neon Clash`, `VS Battle Split`, `Viral Arrow Pop`, `Clean Cinematic`, `3D Spotlight`, `Chrome Showcase`, `Glitch Montage`, `Emerald Hardcore`, `Tier List / Review`, and `Blank Canvas` right from the `+ New Project` modal or switch styles anytime while keeping your screenshot.
- **Next-gen 3D typography & Minecraft nametags:** 3D block extrusion, glossy bevel rim, diagonal metallic sheen, curved arc warp, faux-italic skew, double outline, 3D perspective pitch/yaw, and built-in Minecraft nametag / badge plates (`Minecraftia` auto-detected when installed).
- **Cinema lighting, action particles & pro post-FX:** volumetric God Rays / sunbeams, dual-color VS side rim lighting, 5 procedural particle engines (`Speed Lines`, `Embers`, `Starbursts`, `Leaves`, `Bokeh`), 1-click **Auto Enhance**, Temperature, Vibrance, Clarity, Bloom, Chromatic Aberration, Bottom Fade scrim, and Film Grain.
- **10 built-in vector stickers & magic overlay cutouts:** draggable, rotatable procedural stickers (`Curved Arrow`, `Straight Arrow`, `Highlight Circle`, `Starburst`, `Lightning Bolt`, `Wind Swoosh`, `!`, `?`, `Check`, `Cross`) plus 1-click **Remove BG** magic cutout, YouTube cutout border stroke, Flip X, Rim Glow, and 3D Yaw/Pitch on PNG overlays.
- **Interactive canvas gizmos & YouTube tools:** 4 corner resize handles + top rotation handle (`Shift` snaps 15 deg), Rule-of-Thirds & layer-center snapping, Arrow-key nudging, toggleable `Guides` (`G`) with the bottom-right `13:26` YouTube timestamp safe zone, draggable Before/After split wipe, **Live YouTube Preview** (`Y`) in Dark/Light mode (Home, Sidebar & Mobile sizes), and **Auto `<2 MB` YouTube JPG** export.
- **Fast real-time blur & 72+ gradients:** lag-free Gaussian, Zoom, and Radial blur sliders with multi-stage caching (1,000+ FPS text dragging), 72 curated gradients across 8 categories (with 3-stop Mid color picker & randomizer), and Paint.NET brightened inset border frame + black inner bloom.
- **Full Paint.NET-style layer system:** live checkerboard miniature layer thumbnails, Eye visibility & Lock toggles, drag-to-reorder z-order, `F4` Layer Properties modal, right-click layer menu, all 14 Paint.NET blend modes (`Normal`, `Multiply`, `Additive`, `Color Burn`, `Color Dodge`, `Reflect`, `Glow`, `Overlay`, `Difference`, `Negation`, `Lighten`, `Darken`, `Screen`, `Xor`), and `0-255` opacity.
- **Paste or drop anything:** press `Ctrl+V` (supports Windows Clipboard History `Win+V`) or drag & drop `.png`, `.jpg`, `.webp`, or Paint.NET `.pdn` files straight onto the window.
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
| New Project (12-Style Picker) | `Ctrl+N` |
| Projects Gallery | `Ctrl+P` |
| Paste image from clipboard (`Win+V` supported) | `Ctrl+V` |
| Open background image / `.pdn` | `Ctrl+O` |
| Export PNG / JPG | `Ctrl+S` / `Ctrl+E` |
| Live YouTube Preview (Home / Sidebar / Mobile) | `Y` |
| Toggle Composition Guides & YT Timestamp Safe Zone | `G` |
| Add new text layer / Duplicate layer | `Ctrl+Shift+N` / `Ctrl+J` |
| Layer Properties (Blend Mode, Opacity & Lock) | `F4` or Double-click layer |
| Quick Paint.NET color presets | `Ctrl+1` - `Ctrl+8` |
| Move / Resize / Rotate layer | Drag canvas, corner handles, or top rotate knob |
| Nudge selected layer (1px / 10px) | `Arrow Keys` / `Shift+Arrow Keys` |
| Delete selected layer | `Delete` / `Backspace` |

## CLI Mode

```bash
AutoThumbnailMaker.exe --bg screenshot.png --style smp_3d --title "AI" --subtitle "CHEATER?" --nametag "Opus 5.6" --out thumb.png
```

Run with `--help` for all CLI flags (`--style`, `--preset`, `--auto-enhance`, `--4k`, etc.).
