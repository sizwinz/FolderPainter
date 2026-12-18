from contextlib import closing
from pathlib import Path
import sqlite3
import tempfile
import unittest

import portable_layout as layout


class PackagingTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_stage_uses_contract_names_without_copying_user_data_or_build_debris(self):
        for name in ("FolderPainter-GPUI.exe", layout.CLI, "folderpainter.db", "other.exe"):
            (self.root / name).write_bytes(name.encode())
        dest = self.root / "clean"
        layout.stage(dest, self.root)
        self.assertEqual(sorted(p.name for p in dest.iterdir()), sorted([layout.GUI, layout.CLI, "portable.ini"]))
        self.assertEqual((dest / layout.GUI).read_bytes(), b"FolderPainter-GPUI.exe")
        self.assertEqual((dest / "portable.ini").read_bytes(), layout.INI)

    def test_never_replace_existing_output(self):
        ini = self.root / "portable.ini"
        ini.write_bytes(b"existing")
        with self.assertRaises(FileExistsError):
            layout.stage(self.root, self.root)
        self.assertEqual(ini.read_bytes(), b"existing")

    def test_missing_cli_cannot_pass(self):
        (self.root / "FolderPainter-GPUI.exe").touch()
        with self.assertRaises(FileNotFoundError):
            layout.stage(self.root / "new", self.root)

    def test_refuse_existing_installed_or_legacy_profile(self):
        layout.no_installed_profile(self.root)
        for name in ("FolderPainter", "com.folderpainter.app"):
            with self.subTest(name=name):
                (self.root / name).mkdir()
                with self.assertRaises(RuntimeError):
                    layout.no_installed_profile(self.root)
                (self.root / name).rmdir()

    def test_profile_validation_never_creates_a_missing_db_or_changes_wrong_schema(self):
        db = self.root / "db"
        with self.assertRaises(sqlite3.OperationalError):
            layout.validate_profile(db)
        self.assertFalse(db.exists())
        with closing(sqlite3.connect(db)) as con:
            con.execute("PRAGMA user_version=4")
        before = db.read_bytes()
        with self.assertRaisesRegex(RuntimeError, "SQLite v5"):
            layout.validate_profile(db)
        self.assertEqual(before, db.read_bytes())


if __name__ == "__main__":
    unittest.main()
