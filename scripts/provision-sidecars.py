#!/usr/bin/env python3
"""Copy qpdf, pdftoppm and every library they need into src-tauri/binaries.

Usage: provision-sidecars.py <rust-target> <conda-env-prefix>     (macOS, Linux)

The conda-forge builds run on macOS 11+ and glibc 2.17+. Homebrew and apt builds
only run on systems at least as new as the machine that packaged them.
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

target, prefix = sys.argv[1], Path(sys.argv[2])
mac = "apple" in target
out = Path("src-tauri/binaries")
libdir = out / "lib"
shutil.rmtree(libdir, ignore_errors=True)
libdir.mkdir(parents=True)


def sh(*cmd):
    return subprocess.run([str(c) for c in cmd], check=True, capture_output=True, text=True).stdout


def needed(path):
    """Library names `path` links to, as written in the file."""
    if mac:
        own = sh("otool", "-D", path).splitlines()[1:]
        names = [line.split(" (")[0].strip() for line in sh("otool", "-L", path).splitlines()[1:]]
        return [n for n in names if n not in own and not n.startswith(("/usr/lib/", "/System/"))]
    return sh("patchelf", "--print-needed", path).split()


# The C library must come from the user's own system.
GLIBC = ("libc.so", "libm.so", "libdl.so", "libpthread.so", "librt.so", "ld-linux", "libresolv.so", "libutil.so")

programs = []
for name in ("qpdf", "pdftoppm"):
    dest = out / f"{name}-{target}"
    shutil.copyfile(prefix / "bin" / name, dest)
    dest.chmod(0o755)
    programs.append(dest)

queue, done = list(programs), set()
while queue:
    current = queue.pop()
    for ref in needed(current):
        base = os.path.basename(ref)
        if base in done or (not mac and base.startswith(GLIBC)):
            continue
        if mac and not ref.startswith("@"):
            sys.exit(f"{current} links to {ref}, which won't exist on a user's Mac")
        source = prefix / "lib" / base
        if not source.exists():
            sys.exit(f"{current} needs {base}, which is not in {prefix}/lib")
        done.add(base)
        dest = libdir / base
        shutil.copyfile(source, dest)  # follows symlinks
        dest.chmod(0o755)
        queue.append(dest)

for path in programs + sorted(libdir.iterdir()):
    program = path in programs
    if mac:
        rpaths, lines = set(), sh("otool", "-l", path).splitlines()
        for i, line in enumerate(lines):
            if "LC_RPATH" in line:
                rpaths.add(lines[i + 2].split("path ")[1].split(" (")[0])
        for rpath in rpaths:
            sh("install_name_tool", "-delete_rpath", rpath, path)
        # Libraries are found through the program's rpath, so every reference
        # inside the bundle resolves from one place.
        for ref in needed(path):
            sh("install_name_tool", "-change", ref, f"@rpath/{os.path.basename(ref)}", path)
        if program:
            sh("install_name_tool", "-add_rpath", "@executable_path/../Resources/lib", path)
        sh("codesign", "--force", "--sign", "-", path)
    else:
        # The .deb and .rpm put resources in different folders.
        rpath = "$ORIGIN/../lib/morph-pdf/lib:$ORIGIN/../lib/morph-pdf/binaries/lib" if program else "$ORIGIN"
        sh("strip", "--strip-unneeded", path)
        sh("patchelf", "--force-rpath", "--set-rpath", rpath, path)

print(f"{len(done)} libraries, {sum(f.stat().st_size for f in libdir.iterdir()) / 1e6:.1f} MB")
for f in sorted(libdir.iterdir(), key=lambda f: -f.stat().st_size)[:12]:
    print(f"  {f.stat().st_size / 1e6:6.1f} MB  {f.name}")
