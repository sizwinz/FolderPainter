# Native update preflight (read-only)

Run this **before** an installed or portable rehearsal. It is not an installer
and does not establish that migration, live Explorer, or rollback works.

1. Use the local staging manifest and the matching signed candidate from the
   release owner. No private key is needed by the verifier. Never paste signing
   keys into the app or in a terminal command.
2. From a checkout of the exact candidate, for example:

   ```powershell
   cargo run --locked -p folderpainter-core --example verify_native_update -- nsis 0.4.1 .\staging\latest.json .\staging\FolderPainter_0.5.0_x64-setup.exe
   ```

   For MSI, substitute `msi` and the en-US or zh-CN MSI covered by the chosen
   entry. For portable, substitute `portable` and the signed portable ZIP. The
   ZIP needs its own explicit `windows-x86_64-portable` entry and signature;
   it may not reuse an installer signature. The example version is illustrative.
3. Record the checkout revision, artifact SHA-256, command output, Windows build
   and test profile type in the private VM rehearsal log. A successful exit means
   the proposed release is newer and the bytes have the expected form of release
   signature, not that anything was installed or that the executable ran.

The native verifier uses the embedded production **public** key, requires a
unique signed `version:` and `file:` in the minisign trusted comment, and
checks the signed filename against the original x64 NSIS/MSI/portable naming
convention. There is no test-key override in the example. Older artifacts that
do not meet this future native signing contract are rejected, not grandfathered.
A successful check is not a structural inspection of an installer or a substitute
for Authenticode. The preflight makes no network calls after Cargo has built it.

The core's explicit download API permits HTTPS including redirects, rejects
the offline lock before networking, limits the signature input to 96 MiB,
and returns immutable verified bytes without writing any executable to disk.
It is **not** connected to a startup timer, UI installation action or the
production update feed. The transition from v0.4.1 still uses its own updater.
