"""Platform-independent invariants of the hosted-runner-only legacy data rehearsal."""
import hashlib
from pathlib import Path
import sqlite3
import tempfile
import unittest

import released_portable_profile as lab


class RehearsalTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def test_unrelated_or_changed_download_is_refused_before_writing_an_executable(self):
        app = self.root / "stage"
        with self.assertRaisesRegex(RuntimeError, "digest|length"):
            lab.stage_legacy(app, b"not the pinned archive")
        self.assertFalse(app.exists())

    def test_host_checks_are_fail_closed(self):
        expected = {"GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "github-hosted",
                    "RUNNER_OS": "Windows", "GITHUB_REPOSITORY": "sizwinz/FolderPainter",
                    "GITHUB_REF": "refs/heads/rewrite/gpui"}
        lab.check_runner(expected, "nt")
        for key in expected:
            env = expected.copy()
            del env[key]
            with self.subTest(key=key), self.assertRaises(RuntimeError):
                lab.check_runner(env, "nt")
        with self.assertRaises(RuntimeError):
            lab.check_runner(expected, "posix")

    def test_substituted_backup_never_moves_the_live_candidate(self):
        live = self.root / "live"
        backup = self.root / "backup"
        live.mkdir()
        backup.mkdir()
        (live / "data").write_bytes(b"candidate")
        (backup / "data").write_bytes(b"baseline")
        baseline = lab.inventory(backup)
        (backup / "data").write_bytes(b"modified")
        with self.assertRaisesRegex(RuntimeError, "backup"):
            lab.restore(live, backup, self.root / "parked", baseline)
        self.assertEqual((live / "data").read_bytes(), b"candidate")
        self.assertFalse((self.root / "parked").exists())

    def test_snapshot_rejects_even_empty_sqlite_sidecars(self):
        (self.root / "folderpainter.db-wal").touch()
        with self.assertRaisesRegex(RuntimeError, "sidecar"):
            lab.inventory(self.root)

    def test_cold_reopen_does_not_create_a_missing_db(self):
        with self.assertRaises(sqlite3.OperationalError):
            lab.operations(self.root)
        self.assertFalse((self.root / "data" / "folderpainter.db").exists())

    def test_refuses_equal_candidate_and_legacy_bytes(self):
        exe = self.root / "exe"
        exe.write_bytes(b"legacy")
        with self.assertRaisesRegex(RuntimeError, "identical"):
            lab.swap_cli(exe, exe)
        self.assertEqual(hashlib.sha256(exe.read_bytes()).hexdigest(),
                         hashlib.sha256(b"legacy").hexdigest())


if __name__ == "__main__":
    unittest.main()
