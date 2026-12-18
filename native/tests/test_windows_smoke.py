"""Test launch boundaries using fake bytes and a mocked child, never an EXE."""

from pathlib import Path
import subprocess
import tempfile
import ctypes
import unittest
from unittest.mock import Mock, patch

import windows_smoke


class SmokeGuardTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.binary = Path(tmp.name) / "FolderPainter-GPUI.exe"
        self.binary.write_bytes(b"synthetic")
        self.launch = self.enterContext(patch.object(subprocess, "run"))
        self.desktop = self.enterContext(patch.object(windows_smoke, "require_input_desktop"))

    def test_refuse_no_desktop_and_wrong_binary(self):
        self.desktop.side_effect = RuntimeError("no desktop")
        with self.assertRaisesRegex(RuntimeError, "no desktop"):
            windows_smoke.check_window(self.binary)
        self.desktop.side_effect = None
        installer = self.binary.with_name("setup.exe")
        installer.write_bytes(b"not a preview")
        with self.assertRaises(ValueError):
            windows_smoke.check_window(installer)
        self.launch.assert_not_called()

    def test_launch_only_disposable_copy(self):
        def inspect(command, *, cwd, check, timeout, stdin):
            self.assertEqual(command, [str(cwd / self.binary.name), "--smoke-test", "--portable"])
            self.assertNotEqual(cwd, self.binary.parent)
            self.assertEqual(Path(command[0]).read_bytes(), self.binary.read_bytes())
            self.assertIn("auto_check_updates=false", (cwd / "portable.ini").read_text())
            self.assertEqual((check, timeout, stdin), (True, 45, subprocess.DEVNULL))

        self.launch.side_effect = inspect
        with patch("builtins.print"):
            windows_smoke.check_window(self.binary)
        self.launch.assert_called_once()
        self.assertFalse(self.launch.call_args.kwargs["cwd"].exists())

    def test_reject_changed_temporary_copy_before_launch(self):
        def write_changed_copy(_, destination):
            destination.write_bytes(b"not the built executable")

        with patch.object(
            windows_smoke.shutil, "copyfile", side_effect=write_changed_copy
        ) as copy:
            with self.assertRaisesRegex(RuntimeError, "Smoke executable differs from the build"):
                windows_smoke.check_window(self.binary)

        copy.assert_called_once()
        self.launch.assert_not_called()
        self.assertFalse(copy.call_args.args[1].parent.exists())

    def test_failed_hung_or_non_window_startup_does_not_pass(self):
        for err in (subprocess.TimeoutExpired("fake", 45), subprocess.CalledProcessError(1, "fake")):
            self.launch.side_effect = err
            with self.assertRaises(type(err)):
                windows_smoke.check_window(self.binary)
            self.assertFalse(self.launch.call_args.kwargs["cwd"].exists())
        self.launch.side_effect = lambda *args, **kw: (kw["cwd"] / "data").mkdir()
        with self.assertRaisesRegex(RuntimeError, "data directory"):
            windows_smoke.check_window(self.binary)


class InputDesktopTest(unittest.TestCase):
    def test_deny_service_session_or_inaccessible_desktop_and_close_open_handle(self):
        kernel, user32 = Mock(), Mock()
        with patch.object(windows_smoke.sys, "platform", "win32"), patch.object(
            ctypes, "WinDLL", create=True, side_effect=lambda name, **kw: {
                "kernel32": kernel, "user32": user32,
            }[name],
        ):
            kernel.ProcessIdToSessionId.return_value = True  # Session 0
            with self.assertRaisesRegex(RuntimeError, "interactive Windows session"):
                windows_smoke.require_input_desktop()
            user32.OpenInputDesktop.assert_not_called()

            def desktop_session(pid, out):
                ctypes.cast(out, ctypes.POINTER(ctypes.wintypes.DWORD))[0] = 1
                return True

            kernel.ProcessIdToSessionId.side_effect = desktop_session
            user32.OpenInputDesktop.return_value = None
            with self.assertRaisesRegex(RuntimeError, "accessible input desktop"):
                windows_smoke.require_input_desktop()
            user32.CloseDesktop.assert_not_called()
            user32.OpenInputDesktop.return_value = 42
            user32.CloseDesktop.return_value = True
            windows_smoke.require_input_desktop()
            user32.CloseDesktop.assert_called_once_with(42)


if __name__ == "__main__":
    unittest.main()
