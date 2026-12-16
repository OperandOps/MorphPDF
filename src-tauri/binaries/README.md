# Bundled Binaries

MorphPDF bundles two external binaries:
- **qpdf** — for Protect PDF and Unlock PDF (AES-256 encryption)
- **pdftoppm** — for PDF → Images (page rendering)

CI fetches both with the scripts below. To build locally, run the same script
from the repo root first. Files are named with the Rust target triple.

**Windows**

```powershell
./scripts/provision-sidecars.ps1
```

**macOS or Linux** (needs [micromamba](https://mamba.readthedocs.io) and, on Linux, `patchelf`)

```bash
micromamba create -y -n sidecars --override-channels -c conda-forge qpdf=12.4.3 poppler=26.12.0
python3 scripts/provision-sidecars.py <target-triple> "$(micromamba run -n sidecars printenv CONDA_PREFIX)"
```

The installer puts both programs next to the app's own executable. The app looks
only there, never on PATH, so a broken package fails its self-test:

```bash
MorphPDF --self-test
```
