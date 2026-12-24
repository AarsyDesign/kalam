#!/usr/bin/env python3
"""Buat SHA256SUMS.txt untuk aset rilis Kalam di folder tujuan.

Pakai: python3 scripts/buat-checksum-rilis.py dist/rilis-v0.3.5/aset
Semua berkas di folder itu (kecuali SHA256SUMS.txt sendiri) di-hash.
"""
import hashlib
import pathlib
import sys


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    folder = pathlib.Path(sys.argv[1])
    if not folder.is_dir():
        print(f"Folder tidak ditemukan: {folder}")
        return 1
    lines = []
    for f in sorted(folder.iterdir()):
        if not f.is_file() or f.name == "SHA256SUMS.txt":
            continue
        h = hashlib.sha256()
        with f.open("rb") as fh:
            for chunk in iter(lambda: fh.read(1024 * 1024), b""):
                h.update(chunk)
        lines.append(f"{h.hexdigest()}  {f.name}")
    out = folder / "SHA256SUMS.txt"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{out}: {len(lines)} aset")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
