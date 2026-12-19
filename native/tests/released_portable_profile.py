"""Cross-version portable profile check using the real v0.4.1 release CLI.

For the disposable GitHub-hosted Windows runner only. No install, GUI, update
feed, signing key, registry commands, or user profile input. The two CLIs use
the same on-disk paths. This is a CLI/data rollback, not a signed in-app update.
"""
from contextlib import closing
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import sqlite3
import stat
import subprocess
import tempfile
from urllib.request import urlopen
import zipfile

from portable_layout import CLI, check, no_installed_profile

# GitHub's published v0.4.1 release asset digest, independently pinned here.
NAME = "FolderPainter_0.4.1_x64-portable.zip"
URL = f"https://github.com/sizwinz/FolderPainter/releases/download/v0.4.1/{NAME}"
SIZE = 9_201_673
SHA256 = "c6b6184b2febddbc3c074a0b0e72e8870a1723542879c34bdd9a3448cad79430"
INI = "portable.ini"
SENTINEL = b"unrelated user data; do not change\n"


def check_runner(env, system):
    check(system == "nt" and env.get("GITHUB_ACTIONS") == "true"
          and env.get("RUNNER_ENVIRONMENT") == "github-hosted" and env.get("RUNNER_OS") == "Windows"
          and env.get("GITHUB_REPOSITORY", "").lower() == "sizwinz/folderpainter"
          and env.get("GITHUB_REF") == "refs/heads/rewrite/gpui",
          "Requires FolderPainter rewrite/gpui on a disposable GitHub-hosted Windows runner")


def file_sha(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def stage_legacy(app, raw):
    check(len(raw) == SIZE and hashlib.sha256(raw).hexdigest() == SHA256,
          "Released portable archive length or SHA-256 digest changed; nothing staged")
    # Never expand the archive or run bundled shell/GUI components.
    with zipfile.ZipFile(io.BytesIO(raw)) as release:
        selected = {name: release.read(name) for name in (CLI, INI)}
    app.mkdir()
    for name, content in selected.items():
        (app / name).write_bytes(content)


def inventory(root):
    # Windows read-only/hidden/system bits are meaningful to desktop.ini; do
    # not compare archive/access times, which may change merely by copying.
    rows, pending = {}, [root]
    while pending:
        path = pending.pop()
        info = path.lstat()
        attrs = getattr(info, "st_file_attributes", 0)
        check(not stat.S_ISLNK(info.st_mode) and not attrs & stat.FILE_ATTRIBUTE_REPARSE_POINT,
              "Unexpected link in isolated fixture")
        check(not path.name.lower().endswith(("-wal", "-shm", "-journal")),
              "SQLite sidecar present; refusing to use a non-cold snapshot")
        key = path.relative_to(root).as_posix()
        if stat.S_ISDIR(info.st_mode):
            rows[key] = (None, attrs & 7)
            pending.extend(path.iterdir())
        else:
            check(stat.S_ISREG(info.st_mode), "Unexpected non-file in isolated fixture")
            rows[key] = (file_sha(path), attrs & 7)
    return rows


def restore(live, backup, parked, expected):
    check(inventory(backup) == expected, "Cold backup changed before rollback")
    check(not os.path.lexists(parked), "Refusing to replace an existing parked tree")
    live.rename(parked)
    try:
        backup.rename(live)
    except OSError:
        parked.rename(live)
        raise
    check(inventory(live) == expected, "Restored fixture differs from the cold backup")


def operations(app):
    db = app / "data" / "folderpainter.db"
    check(not any(os.path.lexists(str(db) + s) for s in ("-wal", "-shm", "-journal")),
          "Cold SQLite profile required")
    with closing(sqlite3.connect(db.as_uri() + "?mode=ro&immutable=1", uri=True)) as con:
        check(con.execute("PRAGMA user_version").fetchone() == (5,), "Expected original SQLite schema v5")
        check(con.execute("PRAGMA integrity_check").fetchall() == [("ok",)], "Damaged SQLite profile")
        check(not con.execute("PRAGMA foreign_key_check").fetchall(), "Broken profile references")
        return dict(con.execute("SELECT id, status FROM operations"))


def swap_cli(exe, candidate):
    old, new = file_sha(exe), file_sha(candidate)
    check(old != new, "Candidate and legacy CLI are identical")
    shutil.copyfile(candidate, exe)
    check(file_sha(exe) == new, "Candidate CLI was not staged intact")
    return new


def run_json(exe, *args):
    env = os.environ.copy()
    env.pop("FOLDERPAINTER_PORTABLE", None)  # The real portable.ini is present throughout.
    out = subprocess.run([str(exe), *map(str, args), "--json"], cwd=exe.parent,
                         env=env, encoding="utf-8", capture_output=True, timeout=60)
    check(out.returncode == 0, f"CLI failed ({out.returncode}): {out.stderr} {out.stdout}")
    return json.loads(out.stdout)


def operation_id(report):
    check(report["succeeded_folders"] == 1 and report["failed_folders"] == 0, "Expected one success")
    item, = report["results"]
    check(item["succeeded"] == 1 and item["failed"] == 0 and item["status"] == "completed"
          and item["operation_id"], "Expected a real completed history entry")
    return item["operation_id"]


def rehearse(root, candidate, released):
    live, backup, parked = (root / p for p in ("live", "cold", "parked"))
    live.mkdir()
    app, folder = live / "Portable", live / "Painted 綠 Folder"
    stage_legacy(app, released)
    exe = app / CLI
    old_sha = file_sha(exe)
    folder.mkdir()
    sentinel = folder / "unrelated.txt"
    sentinel.write_bytes(SENTINEL)
    check(run_json(exe, "--version") == {"name": "FolderPainter", "version": "0.4.1"},
          "Wrong v0.4.1 CLI")
    old = operation_id(run_json(exe, "--apply-preset", "blue", folder, "--portable"))
    before = run_json(exe, "--get-current-icon", folder)
    check(before["has_custom_icon"] and before["resolved_exists"] and
          Path(before["resolved_path"]).samefile(folder / ".folderpainter.ico"),
          "Released CLI did not write the expected folder-local icon")
    check(operations(app).get(old) == "completed", "Legacy CLI did not persist history")

    expected = inventory(live)
    # /COPY:DAT and /DCOPY:DAT retain the Windows attributes used by Explorer.
    # No mirror/delete options; the source and newly created destination are
    # entirely inside this invocation's unique, clean RUNNER_TEMP directory.
    backup.mkdir()
    robocopy = Path(os.environ["SystemRoot"]) / "System32" / "robocopy.exe"
    result = subprocess.run([str(robocopy), str(live), str(backup), "/E", "/COPY:DAT",
                             "/DCOPY:DAT", "/R:0", "/W:0", "/XJ"], timeout=60)
    check(0 <= result.returncode < 8 and inventory(backup) == expected,
          "Cold backup did not preserve bytes and Windows folder/icon attributes")

    new_sha = swap_cli(exe, candidate)
    check(run_json(exe, "--get-current-icon", folder) == before, "Candidate lost icon assignment")
    new = operation_id(run_json(exe, "--restore", folder))
    check(new != old and not run_json(exe, "--get-current-icon", folder)["has_custom_icon"],
          "Candidate did not restore the default icon")
    history = operations(app)
    check(history.get(old) == history.get(new) == "completed", "Cross-version history lost")
    check(sentinel.read_bytes() == SENTINEL, "Unrelated file changed in candidate")

    restore(live, backup, parked, expected)
    check(file_sha(exe) == old_sha and file_sha(parked / "Portable" / CLI) == new_sha,
          "Incorrect binaries after cold rollback")
    check(run_json(exe, "--get-current-icon", folder) == before, "Legacy CLI could not reopen")
    history = operations(app)
    check(history.get(old) == "completed" and new not in history, "Wrong history after rollback")
    check(sentinel.read_bytes() == SENTINEL, "Unrelated file changed after rollback")
    return {"check": "released_portable_cli_cold_rollback", "old_archive_sha256": SHA256,
            "legacy_cli_sha256": old_sha, "candidate_cli_sha256": new_sha, "sqlite_schema": 5,
            "gui_tested": False, "installed_upgrade_tested": False, "signed_update_tested": False}


def main():
    check_runner(os.environ, os.name)
    candidate = (Path(os.environ["CARGO_TARGET_DIR"]) / "debug" / CLI).resolve(strict=True)
    local = Path(os.environ["LOCALAPPDATA"]).resolve(strict=True)
    no_installed_profile(local)
    with urlopen(URL, timeout=45) as response:
        check(response.geturl().lower().startswith("https://"), "HTTPS download required")
        released = response.read(SIZE + 1)
    with tempfile.TemporaryDirectory(prefix="fp-released-portable-", dir=os.environ["RUNNER_TEMP"]) as tmp:
        evidence = rehearse(Path(tmp), candidate, released)
    no_installed_profile(local)
    print(json.dumps({**evidence, "commit": os.environ["GITHUB_SHA"]}, sort_keys=True))


if __name__ == "__main__":
    main()
