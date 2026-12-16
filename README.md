# MorphPDF — All-in-One PDF Toolkit

Every PDF tool you need. One price. Forever.

A fast, private, offline desktop app for PDF conversion and manipulation.
Built with **Tauri + Rust** backend and **React** frontend.

---

## 15 Tools Included

### Morph (Convert)
| Tool | Description |
|------|-------------|
| DOCX → PDF | Word to PDF with images and formatting |
| PDF → DOCX | PDF to editable Word document |
| Images → PDF | Combine images into a single PDF |
| PDF → Images | Extract pages as PNG/JPG (bundled pdftoppm) |

### Create
| Tool | Description |
|------|-------------|
| Create PDF | Generate blank, lined, grid, or dot-grid PDFs |

### Edit
| Tool | Description |
|------|-------------|
| Page Manager | Reorder, delete, duplicate, insert blank pages |
| Watermark | Stamp text watermark on every page |
| Page Numbers | Add page numbers in any position |
| Redact Pages | Permanently blackout sensitive pages |

### Tools
| Tool | Description |
|------|-------------|
| Merge PDFs | Combine multiple PDFs into one |
| Split PDF | Extract pages / split into individual files |
| Compress PDF | Reduce file size with smart recompression |
| Rotate Pages | Rotate by 90°/180°/270° |
| Protect PDF | Add AES-256 password protection (bundled qpdf) |
| Unlock PDF | Remove password protection (bundled qpdf) |

MorphPDF works 100% offline. It has no updater, telemetry or license check.

**[Get the installers on Gumroad](https://operand.gumroad.com/l/MorphPDF)** for Windows, macOS and Linux. The source is here to read and build.

---

## Quick Start

```bash
# Prerequisites: Node.js 18+, Rust (stable)
cargo install tauri-cli
npm install
cargo tauri dev
```

### Bundled binaries (required before building)

MorphPDF bundles qpdf and pdftoppm for protect/unlock and PDF→Images.
Place the correct binaries in `src-tauri/binaries/` — see `src-tauri/binaries/README.md` for the scripts that fetch them.

---

## Project Structure

```
MorphPDF/
├── src/                     # React frontend
│   ├── App.jsx              # Tool registry + routing
│   └── components/
│       ├── HomeScreen.jsx   # Tool grid (4 categories)
│       ├── Workspace.jsx    # Standard conversion UI
│       ├── PageManager.jsx  # Page reorder/delete UI
│       └── CreatePDF.jsx    # PDF creation UI
├── src-tauri/               # Rust backend
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── binaries/            # Bundled qpdf + pdftoppm
│   └── src/
│       ├── main.rs          # 17 Tauri commands
│       └── converters/      # One file per tool
├── landing-page/            # Marketing website
└── .github/workflows/
    └── release.yml          # CI/CD for all platforms
```

---

## Building

```bash
cargo tauri build
```

Output:
- **Windows**: `src-tauri/target/release/bundle/nsis/MorphPDF_1.7.2_x64-setup.exe`
- **macOS**: `src-tauri/target/release/bundle/dmg/MorphPDF_1.7.2_x64.dmg`
- **Linux**: `src-tauri/target/release/bundle/appimage/morph-pdf_1.7.2_amd64.AppImage`

### Cross-platform builds via GitHub Actions
```bash
git tag v1.7.2
git push origin v1.7.2
```

This builds every installer, installs each one on a clean machine, runs the app's
self-test, and collects the files in a **draft** release. Upload those files to
Gumroad. Don't publish the draft, because that would make them free to download.

---

## Pre-Ship Checklist

- [ ] Update the version in `package.json`, `tauri.conf.json` and `Cargo.toml`, plus both lockfiles
- [ ] Test all 15 tools with real files on Windows
- [ ] Build and test on macOS and Linux
- [ ] Set up Gumroad/Lemon Squeezy product page

---

## License

© 2026 MorphPDF / OperandOps. All rights reserved.
