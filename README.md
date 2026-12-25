# Loupe WEdits

A forked and enhanced edition of [GNOME Image Viewer (Loupe)](https://gitlab.gnome.org/GNOME/loupe) 51.2 that adds Windows Photos-inspired editing, vector markup, pixelation redaction, exact-pixel color picking, color grading, filter presets, straightening, and resize/export tools — all inside a consistent GTK 4 / Libadwaita dark UI.

## Features

Loupe WEdits keeps Loupe's fast GPU rendering and sandboxed `glycin` decoding, and upgrades the **Edit** view into a unified **3-tab sidebar** (`Adjust` | `Markup` | `Color`):

### Adjust
- All upstream Loupe crop aspect ratios (`Free`, `Original`, `Square`, `5:4`, `4:3`, `3:2`, `16:9`) and orientation toggle
- Rotate CW/CCW and Flip Horizontally/Vertically
- **Freeform Straighten slider (`-45°` to `+45°`)** with live auto-zoomed rotation preview and full-resolution Cairo baking on save
- **Rule-of-Thirds grid overlay** (auto-shown while straightening, or toggled manually)

### Markup
- **Tools:** Select, Pen, Pencil, Highlighter (multiply blend), Eraser, **Pixelate / Redact** (real mosaic blocks sampled directly from the image pixels), Color Picker, Text, and auto-numbering **Step Stamps (`① ② ③`)** with counter reset
- **Shapes:** Line, Arrow, Rectangle, Ellipse with a **Fill Shapes** toggle
- **Photoshop-style dashed selection box** with 4 corner resize handles:
  - Drag to move, drag corners to resize, recolor/resize/adjust opacity live from the sidebar
  - Text annotations auto-select on creation; double-click text to edit inline
  - `Delete` / `Backspace` deletes the selected annotation
- **Pinned Color Picker:** Hover previews pixels live; clicking locks the sampled color ring right on the pixel so you can move to the sidebar to copy `HEX`, `RGB`, or `HSL`
- **Collapsible compact rail:** Click the arrow at the bottom of the Markup sidebar to collapse it into a narrow icon-only vertical rail on the side; click the expand arrow to return to the full 3-tab sidebar
- Full **Undo / Redo** (`Ctrl+Z` / `Ctrl+Shift+Z`) and Clear

### Color
- **Auto Enhance** one-click button and **Compare Original** toggle
- **Filter Presets:** `Original`, `Vivid`, `Cool`, `Warm`, `Dramatic`, `Matte`, `B&W High`
- **Save Custom Presets** (stored in `~/.config/loupe-wedits/presets.tsv`) with one-click delete
- **Light:** Exposure, Brightness, Contrast, Highlights, Shadows
- **Color:** Saturation, Warmth, Tint, Hue
- **Detail & Effects:** Sharpness, Vignette, Grayscale, Sepia
- Double-click any slider value label to reset that individual slider
- Live GPU preview via `push_color_matrix` + radial vignette + cached tonal/sharpness preview texture

### Export & Clipboard
- **Copy Edited Image (`Ctrl+Shift+C`)** directly to the clipboard from the headerbar without saving to disk
- **Export… dialog** (in the **Save** menu): resize by Width × Height (with Lock Aspect Ratio) or `25%–200%` scale chips, convert format (`PNG`, `JPEG`, `WebP`, `TIFF`, `BMP`), adjust quality, and view live estimated file size
- Geometric-only edits keep Loupe's fast `glycin::Editor::apply_complete` path; straightening, color, markup, redaction, and export options render at full resolution via Cairo + `glycin::Creator`

## Install Options

Prebuilt packages (`.flatpak` and Fedora `.rpm`) are built automatically via [GitHub Actions](.github/workflows/build-packages.yml) on every push to `main` and attached to Releases on `v*` tags:

- **Flatpak (all Linux distros):**
  ```bash
  flatpak install --user loupe-wedits.flatpak
  flatpak run org.gnome.LoupeWedits
  ```
- **Fedora RPM:**
  ```bash
  sudo dnf install ./loupe-wedits-*.rpm
  ```
- **Arch Linux (`PKGBUILD`):**
  ```bash
  cd packaging/arch
  makepkg -si
  ```

## Building & Installing (Fedora)

### Prerequisites
```bash
sudo dnf builddep loupe
```
*(Key dev dependencies: `gtk4-devel`, `libadwaita-devel`, `libgweather-devel`, `glycin-devel`, `libseccomp-devel`, `meson`, `ninja-build`, `cargo`, `rustc` ≥ 1.93.)*

### Build & Install Side-by-Side
Loupe WEdits uses app ID `org.gnome.LoupeWedits` (or `org.gnome.LoupeWedits.Devel` with `-Dapp_id_suffix=.Devel`), so it installs cleanly alongside system GNOME Image Viewer (`/usr/bin/loupe`).

```bash
meson setup build --prefix="$HOME/.local" -Dapp_id_suffix=.Devel -Dprofile=dev -Dx11=disabled
ninja -C build
ninja -C build install
```

Run it with:
```bash
loupe-wedits
# or open an image directly:
loupe-wedits /path/to/image.png
```

For an optimized release build:
```bash
meson setup build --prefix="$HOME/.local" -Dapp_id_suffix=.Devel -Dprofile=release -Dx11=disabled
ninja -C build
ninja -C build install
```

## Keyboard Shortcuts (Edit View)

| Shortcut | Action |
| --- | --- |
| `Ctrl+S` | Replace Original (moves original to Trash) |
| `Ctrl+Shift+S` | Save As… |
| `Ctrl+Shift+C` | Copy Edited Image to Clipboard |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / Redo Markup |
| `Delete` / `Backspace` | Delete Selected Markup Annotation |
| `Ctrl+Enter` | Apply Crop Selection |
| `H` / `V` | Flip Horizontally / Vertically |
| `Ctrl+R` / `Ctrl+Shift+R` | Rotate Clockwise / Counter-Clockwise |
| `Esc` | Deselect Annotation or Exit Edit View |

## Upstream & License

Based on [GNOME Loupe](https://gitlab.gnome.org/GNOME/loupe) 51.2 (original copyright Christopher Davis, Sophie Herold, and GNOME Loupe contributors).

Licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [COPYING.md](COPYING.md) for details.
