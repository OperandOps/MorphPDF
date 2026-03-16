# Bundled Binaries

MorphPDF bundles two external binaries:
- **qpdf** — for Protect PDF and Unlock PDF (AES-256 encryption)
- **pdftoppm** — for PDF → Images (page rendering)

Both need to be placed here before building. Name them with the Rust target triple.

---

## qpdf

Download from: https://github.com/qpdf/qpdf/releases/latest

Get the `.zip` release (not the installer). Extract and copy from `bin/`:

| Platform             | Filename                                  |
|----------------------|-------------------------------------------|
| Windows x64          | `qpdf-x86_64-pc-windows-msvc.exe`         |
| macOS Apple Silicon  | `qpdf-aarch64-apple-darwin`               |
| macOS Intel          | `qpdf-x86_64-apple-darwin`               |
| Linux x64            | `qpdf-x86_64-unknown-linux-gnu`           |

**Windows:** Also copy all `.dll` files from the qpdf `bin/` folder into this directory.

```powershell
copy path\to\qpdf-release\bin\qpdf.exe src-tauri\binaries\qpdf-x86_64-pc-windows-msvc.exe
copy path\to\qpdf-release\bin\*.dll    src-tauri\binaries\
```

---

## pdftoppm (part of poppler-utils)

Download from: https://github.com/oschwartz10612/poppler-windows/releases/latest  
(Windows pre-built. macOS: `brew install poppler`. Linux: `apt install poppler-utils`)

| Platform             | Filename                                       |
|----------------------|------------------------------------------------|
| Windows x64          | `pdftoppm-x86_64-pc-windows-msvc.exe`          |
| macOS Apple Silicon  | `pdftoppm-aarch64-apple-darwin`                |
| macOS Intel          | `pdftoppm-x86_64-apple-darwin`                 |
| Linux x64            | `pdftoppm-x86_64-unknown-linux-gnu`            |

**Windows:** Copy `pdftoppm.exe` and all DLLs from the poppler `Library/bin/` folder:

```powershell
copy path\to\poppler-release\Library\bin\pdftoppm.exe src-tauri\binaries\pdftoppm-x86_64-pc-windows-msvc.exe
copy path\to\poppler-release\Library\bin\*.dll        src-tauri\binaries\
```

---

## Notes

- DLLs (Windows) don't need renaming — only the main exe needs the target triple suffix
- All features except Protect/Unlock/PDF→Images work without any of these binaries
- The app resolves binaries relative to the installed exe at runtime
