"""Stage runtime files and verify that the final APK ships each one intact."""

import argparse
import hashlib
from pathlib import Path
import shutil
from zipfile import ZipFile


def stage(destination):
    if destination.exists():
        shutil.rmtree(destination)
    digest = hashlib.sha256()
    count = 0
    for source in (Path("assets"), Path("DLC/mobile-legacy")):
        if not source.is_dir():
            raise SystemExit(f"Missing runtime resources: {source}")
        files = sorted(path for path in source.rglob("*") if path.is_file())
        if not files:
            raise SystemExit(f"Empty runtime resource directory: {source}")
        for path in files:
            output = destination / path
            output.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, output)
            digest.update(path.as_posix().encode("utf-8") + b"\x00")
            with output.open("rb") as file:
                digest.update(hashlib.file_digest(file, "sha256").digest())
        count += len(files)
    (destination / "royale-resources.id").write_text(digest.hexdigest(), encoding="ascii")
    print(f"Staged {count} runtime files")


def verify(destination, apk, abi):
    resources = {
        "assets/" + path.relative_to(destination).as_posix(): path
        for path in destination.rglob("*") if path.is_file()
    }
    with ZipFile(apk) as archive:
        names = archive.namelist()
        if len(set(names)) != len(names):
            raise SystemExit(f"Duplicate entries in {apk}")
        libs = {name.split("/")[1] for name in names if name.startswith("lib/") and name.endswith(".so")}
        if libs != {abi} or f"lib/{abi}/libroyale_game_mini.so" not in names or "classes.dex" not in names:
            raise SystemExit(f"Missing Java launcher or incorrect native libraries in {apk}: {libs}")
        if {name for name in names if name.startswith("assets/") and not name.endswith("/")} != resources.keys():
            missing = sorted(resources.keys() - set(names))
            raise SystemExit(f"Runtime resource list differs in {apk}; missing: {missing[:10]}")
        for name, path in resources.items():
            with archive.open(name) as packaged, path.open("rb") as staged:
                if hashlib.file_digest(packaged, "sha256").digest() != hashlib.file_digest(staged, "sha256").digest():
                    raise SystemExit(f"Resource changed while packaging: {name}")
    print(f"Verified Java launcher, {abi} libraries and {len(resources) - 1} runtime files: {apk.name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("stage").add_argument("destination", type=Path)
    check = commands.add_parser("verify")
    check.add_argument("destination", type=Path)
    check.add_argument("apk", type=Path)
    check.add_argument("abi")
    args = parser.parse_args()
    if args.command == "stage":
        stage(args.destination)
    else:
        verify(args.destination, args.apk, args.abi)
