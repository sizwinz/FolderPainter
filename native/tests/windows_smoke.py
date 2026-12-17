"""Opt-in window creation only. Do not use this as an installed upgrade test."""

import ctypes
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def require_input_desktop():
    if sys.platform != "win32":
        raise RuntimeError("A real Windows desktop is required; no smoke test ran.")
    from ctypes import wintypes

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.ProcessIdToSessionId.argtypes = (wintypes.DWORD, ctypes.POINTER(wintypes.DWORD))
    kernel.ProcessIdToSessionId.restype = wintypes.BOOL
    session = wintypes.DWORD()
    if not kernel.ProcessIdToSessionId(os.getpid(), ctypes.byref(session)) or not session.value:
        raise RuntimeError("No interactive Windows session; no smoke test ran.")

    user32 = ctypes.WinDLL("user32", use_last_error=True)
    user32.OpenInputDesktop.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
    user32.OpenInputDesktop.restype = wintypes.HANDLE
    user32.CloseDesktop.argtypes = (wintypes.HANDLE,)
    user32.CloseDesktop.restype = wintypes.BOOL
    desktop = user32.OpenInputDesktop(0, False, 0x0001)  # DESKTOP_READOBJECTS
    if not desktop:
        raise RuntimeError("No accessible input desktop; no smoke test ran.")
    if not user32.CloseDesktop(desktop):
        raise ctypes.WinError(ctypes.get_last_error())


def check_window(binary):
    require_input_desktop()
    if binary.name != "FolderPainter-GPUI.exe" or not binary.is_file():
        raise ValueError("Expected the built FolderPainter-GPUI.exe, not an installer.")
    digest = hashlib.sha256(binary.read_bytes()).hexdigest()
    with tempfile.TemporaryDirectory(prefix="FolderPainter-smoke-") as directory:
        root = Path(directory)
        exe = root / binary.name
        shutil.copyfile(binary, exe)
        if hashlib.sha256(exe.read_bytes()).hexdigest() != digest:
            raise RuntimeError("Smoke executable differs from the build.")
        # Smoke does not open the library. Keep a disposable portable root too,
        # so even a future normal startup cannot adopt the current profile.
        (root / "portable.ini").write_text(
            "[Settings]\ndisable_all_online_providers=true\nauto_check_updates=false\n",
            encoding="utf-8",
        )
        subprocess.run(
            [str(exe), "--smoke-test", "--portable"],
            cwd=root, check=True, timeout=45, stdin=subprocess.DEVNULL,
        )
        if (root / "data").exists():
            raise RuntimeError("Window-only smoke unexpectedly initialized a data directory.")
    print(f"GPUI window creation exited successfully. EXE SHA-256: {digest}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python windows_smoke.py path/to/FolderPainter-GPUI.exe")
    try:
        check_window(Path(sys.argv[1]))
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as err:
        sys.exit(f"GPUI window smoke failed: {err}")
