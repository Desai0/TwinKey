"""Package already compiled TwinKey releases. Python 3.11+."""
from pathlib import Path
import filecmp
import plistlib
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
TARGET = ROOT / "target"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
NAME = "TwinKey"


def universal():
    blobs = []
    toc = bytearray(struct.pack(">II", 0xCAFEBABE, 2))
    offset = 48
    for target, cpu in [("x86_64", 0x1000007), ("aarch64", 0x100000C)]:
        path = TARGET / f"{target}-apple-darwin" / "release" / NAME
        data = path.read_bytes()
        magic, kind, subtype = struct.unpack_from("<III", data)
        if magic != 0xFEEDFACF or kind != cpu:
            raise ValueError(f"Unexpected architecture in {path}")
        pad = -offset % 16384
        blobs.extend([bytes(pad), data])
        offset += pad
        toc.extend(struct.pack(">5I", cpu, subtype, offset, len(data), 14))
        offset += len(data)
    return bytes(toc) + b"".join(blobs)


def mac(work):
    app = work / "TwinKey.app"
    contents = app / "Contents"
    resources = contents / "Resources"
    resources.mkdir(parents=True)
    (contents / "MacOS").mkdir()
    exe = contents / "MacOS" / NAME
    exe.write_bytes(universal())
    exe.chmod(0o755)
    icon = max(TARGET.glob("aarch64-apple-darwin/release/build/twinkey-*/out/twinkey.icns"),
               key=lambda p: p.stat().st_mtime)
    shutil.copyfile(icon, resources / "TwinKey.icns")
    notices(resources)
    info = dict(CFBundleName=NAME, CFBundleDisplayName=NAME, CFBundleExecutable=NAME,
                CFBundleIdentifier="app.twinkey.switcher", CFBundlePackageType="APPL",
                CFBundleIconFile="TwinKey.icns", CFBundleVersion=VERSION,
                CFBundleShortVersionString=VERSION, CFBundleDevelopmentRegion="ru",
                LSMinimumSystemVersion="11.0", NSHighResolutionCapable=True, LSUIElement=True,
                NSAccessibilityUsageDescription="Исправлять слова и выделенный текст в редакторах.",
                NSInputMonitoringUsageDescription="Распознавать Shift и момент завершения слова.")
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    if sys.platform == "darwin":
        subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
    else:
        rc = TARGET / "rcodesign.exe"
        subprocess.run([str(rc) if rc.exists() else "rcodesign", "sign", str(app)], check=True)
    dest = DIST / "TwinKey-macOS-Universal.zip"
    with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED) as z:
        for path in sorted(app.rglob("*")):
            if path.is_file():
                entry = zipfile.ZipInfo.from_file(path, path.relative_to(work).as_posix())
                entry.create_system = 3
                entry.external_attr = (stat.S_IFREG | (0o755 if path == exe else 0o644)) << 16
                z.writestr(entry, path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
    with zipfile.ZipFile(dest) as z:
        path = "TwinKey.app/Contents/MacOS/TwinKey"
        if z.testzip() or not (z.getinfo(path).external_attr >> 16) & 0o111:
            raise ValueError("Invalid app archive")
        data = z.read(path)
        for offset in (8,28):
            cpu, _, pos, size, _ = struct.unpack_from(">5I", data, offset)
            if pos + size > len(data) or struct.unpack_from("<I",data,pos+4)[0] != cpu:
                raise ValueError("Invalid universal executable")
    print(dest)


def notices(directory):
    for license_path in [ROOT / "assets/OFL-Onest.txt", ROOT / "data/LICENSE-typos.txt",
                         ROOT / "data/LICENSE-eyo.txt", ROOT / "NOTICE.md", ROOT / "data/TATOEBA.txt"]:
        shutil.copy(license_path, directory)


if __name__ == "__main__":
    DIST.mkdir(exist_ok=True)
    windows = TARGET / "release/TwinKey.exe"
    if sys.platform == "win32" and "--macos" not in sys.argv:
        target = DIST / "Windows"
        target.mkdir(exist_ok=True)
        installed = target / windows.name
        # The Windows process may already be running this exact build.
        if not installed.is_file() or not filecmp.cmp(windows, installed, shallow=False):
            shutil.copyfile(windows, installed)
        notices(target)
        print(shutil.make_archive(str(DIST / "TwinKey-Windows-x64"), "zip", target))
    if sys.platform == "darwin" or "--macos" in sys.argv:
        with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
            mac(Path(tmp))
