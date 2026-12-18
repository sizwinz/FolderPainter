"""Rehearse the native Windows portable binary layout in a fresh temp directory.

No installer, production feed, source profile, registry hooks or public ZIP.
Use freshly built workspace binaries on a disposable Windows runner only.
"""
import argparse
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile

REPO = Path(__file__).resolve().parents[2]
GUI = "FolderPainter.exe"
CLI = "folderpainter-cli.exe"
INI = b"[Settings]\r\ndisable_all_online_providers=true\r\nauto_check_updates=false\r\n"
BLOCKED = "Installed startup is disabled until the upgrade and recovery checks are approved."
PROBE = "portable-layout-rehearsal"


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def stage(directory, binaries):
    # Never merge with, clean, or replace an existing directory.
    directory.mkdir()
    for source, dest in (("FolderPainter-GPUI.exe", GUI), (CLI, CLI)):
        shutil.copyfile(binaries / source, directory / dest)
    (directory / "portable.ini").write_bytes(INI)


def no_installed_profile(local):
    for name in ("com.folderpainter.app", "FolderPainter"):
        check(not os.path.lexists(local / name), "Expected a clean disposable Windows account")


def validate_profile(db):
    # mode=rw refuses to create a database at the wrong location.
    with closing(sqlite3.connect(db.resolve().as_uri() + "?mode=rw", uri=True)) as connection:
        check(connection.execute("PRAGMA user_version").fetchone() == (5,), "Expected SQLite v5")
        with connection:
            connection.execute(
                "INSERT INTO collections(id, name, created_at, updated_at) VALUES (?,?,0,0)",
                (PROBE, PROBE),
            )


def rehearse(root, binaries, version, local):
    no_installed_profile(local)
    stage_dir = root / "FolderPainter Portable"
    stage(stage_dir, binaries)
    env = dict(os.environ)
    env.pop("FOLDERPAINTER_PORTABLE", None)  # Only the packaged portable.ini can select the profile.

    def run(name, *args):
        return subprocess.run([str(stage_dir / name), *args], cwd=root, env=env,
                              text=True, encoding="utf-8", capture_output=True, timeout=30)

    def read_json(name, *args):
        result = run(name, *args)
        check(result.returncode == 0, f"{name} {args}: {result.returncode} {result.stderr}")
        return json.loads(result.stdout)

    expected = {"name": "FolderPainter", "version": version}
    for exe in (GUI, CLI):
        check(read_json(exe, "--version", "--json") == expected, f"Version mismatch: {exe}")
    check(not (stage_dir / "data").exists(), "Version queries unexpectedly initialized a profile")

    # Never request a registry hook. Confirm the *installed-shell* candidate
    # reached the admission gate, not an unrelated error or the preview parser.
    refusal = run(GUI, "--list-collections", "--json")
    check(refusal.returncode == 1 and BLOCKED in refusal.stderr,
          f"Unexpected GUI admission result: {refusal.returncode} {refusal.stderr}")
    check(not (stage_dir / "data").exists(), "Rejected GUI command initialized a profile")

    check(isinstance(read_json(CLI, "--list-collections", "--json"), list), "Expected collections")
    validate_profile(stage_dir / "data" / "folderpainter.db")
    # Both binaries and the v5 data move together. Absolute paths to the old
    # test directory or a fallback to the installed profile cannot satisfy this.
    relocated = root / "Renamed 綠 Folder"
    stage_dir.rename(relocated)
    stage_dir = relocated
    rows = read_json(CLI, "--list-collections", "--json")
    check(any(row["id"] == PROBE and row["name"] == PROBE for row in rows),
          "Relocated CLI did not read its own portable SQLite profile")
    check((stage_dir / "portable.ini").read_bytes() == INI, "Changed portable preferences")
    no_installed_profile(local)
    for name in (GUI, CLI):
        with (stage_dir / name).open("rb") as binary:
            print(f"{name} sha256={hashlib.file_digest(binary, 'sha256').hexdigest()}")
    print("PASS: packaged names, versions, admission guard, portable v5 database relocation.")
    print("NOT tested: GUI startup, shell installation, signed updates or rollback.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", type=Path, help="Trusted Cargo output for installed-shell GUI and CLI")
    parser.add_argument("--disposable-windows-vm", action="store_true", help="Confirm a clean disposable VM")
    args = parser.parse_args()
    check(os.name == "nt" and args.disposable_windows_vm, "Requires an explicitly disposable Windows VM")
    local = Path(os.environ["LOCALAPPDATA"])
    check(local.is_absolute() and local.is_dir(), "Missing Windows local app-data directory")
    version = json.loads((REPO / "package.json").read_text(encoding="utf-8"))["version"]
    with tempfile.TemporaryDirectory(prefix="folderpainter-package-") as temp:
        rehearse(Path(temp), args.binaries.resolve(strict=True), version, local)


if __name__ == "__main__":
    main()
