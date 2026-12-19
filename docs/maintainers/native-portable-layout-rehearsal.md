# Native portable binary layout rehearsal

The installed-shell CI job builds a debug GPUI binary and a headless CLI, stages
private copies under the v0.4.1 portable names (`FolderPainter.exe` and
`folderpainter-cli.exe`), and launches the copies from a different working
directory. Both must report the current package version. The GUI must still
refuse profile access without creating data; the CLI must find the adjacent
`portable.ini`, create schema v5 and read the same test collection after
moving the entire directory to a path containing spaces and non-ASCII text.

To repeat using **release binaries** on a clean, disposable Windows account
with Python 3.11+ and the Windows Rust/GPUI toolchain, run from the checkout:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $PWD 'target'
cargo build -p folderpainter-native --locked --release --no-default-features --features installed-shell --bin FolderPainter-GPUI
if ($LASTEXITCODE -ne 0) { throw 'GPUI build failed' }
cargo build -p folderpainter --locked --release --no-default-features --features bundled-catalog --bin folderpainter-cli
if ($LASTEXITCODE -ne 0) { throw 'CLI build failed' }
python -B native/tests/portable_layout.py "$env:CARGO_TARGET_DIR\release" --disposable-windows-vm
```

The script reports both executable hashes. It accepts no profile input,
refuses an account with an existing FolderPainter profile and creates no
public archive. It neither installs shell components nor publishes updates.
The existing stable portable builder remains unchanged.

**Not a release sign-off:** a synthetic CLI profile is not a real v0.4.1
upgrade, and a deliberate GUI refusal is not a successful launch. Keep the
[release gates](native-release-gates.md) for interactive Explorer, signed
updates and cold rollback separate.
