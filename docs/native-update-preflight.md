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

### Batch check for a complete staged Windows release

Once a signed candidate set exists, put only `latest.json`, the NSIS setup,
the en-US and zh-CN MSIs, the portable ZIP and each corresponding `.sig` in
one staging directory. Use the production public key verification without
changing the live feed:

```powershell
cargo run --locked -p folderpainter-core --example verify_staged_release -- 0.4.1 .\staging
```

This checks every signature and emits SHA-256 receipts only when the entire
set passes. The generic `windows-x86_64` target must still point to NSIS for
v0.4.1. One MSI language can be routed; this check verifies the other language
as a separately signed download. It does not prove actual upgrade or rollback.

### Private MSI install handoff (not enabled in normal builds)

There is now an opt-in native command for the **installer-migration portion**
of the Windows rehearsal. It does not implement an in-app update button. Do
not run it on your workstation. Use an isolated standard-user Windows x64 VM,
without writable host folders. Install only the actual v0.4.1 **MSI** in one
supported language; do not mix in NSIS or a portable copy. Seed test data, close
**all** FolderPainter GUI, CLI and update processes, make cold backups of the
profile, icon assets and painted test folders, then snapshot the VM. This
command checks MSI registrations, not concurrent NSIS/portable installations,
and does not enforce an all-writers lock. Verify those conditions yourself.
It writes Windows Installer state; the cold backup and snapshot are not optional.

Build the exact checkout with the MSI feature **alone** on Windows. Place the
compiled executable outside the installed and portable applications. Copy the
local staging manifest and matching, self-contained signed MSI into the VM.
The MSI must be signed in the format described above by the existing trusted
release signer; do not copy a private key. A throwaway-key test of the policy
is not a signature from the production signer, and there is no runtime key
override. No public feed, release, public tag or signing workflow is required
or changed by building this feature.

```powershell
cargo build --locked -p folderpainter-native --release --features msi-rehearsal --bin FolderPainter-GPUI
# Only on the disposable VM; select the candidate matching the installed language.
$p = Start-Process -Wait -PassThru -NoNewWindow -FilePath .\target\release\FolderPainter-GPUI.exe -ArgumentList '--rehearse-signed-msi --disposable-vm-confirmed ".\staging\latest.json" ".\staging\FolderPainter_0.5.0_x64_en-US.msi"'
$p.ExitCode
```

`0.5.0` above is an example, not a published candidate. Do not build with
`installed-shell` or `personal-community-testing`; the feature is deliberately
incompatible with those. In particular, do not rename a preview EXE or open
the regular user profile to enable this path.

The running command reads the installed version from Windows Installer. It
requires exactly one installed related product (using the legacy WiX
UpgradeCode); NSIS/portable, missing/advertised/ambiguous installs, same
version, downgrades and a language switch are refused. The candidate must
have the same product family and language, a different product code for the
major upgrade, the exact signed x64 filename/version, embedded cabinets, and
an existing-product removal action. It stages the verified bytes under the VM
user's local app data, checks them again under a no-write/no-delete handle,
and invokes Windows Installer with its normal interactive UI. No install
arguments or paths from the feed are executed. Windows Installer/UAC may
prompt. The command doesn't silently elevate or force a reboot. Once
installation is attempted it retains that verified staging directory for
Windows Installer repair; discard it with the VM, not while testing repair.

Exit zero means the **registered product, version and language match after
the MSI call**. It does not prove a GPUI window opened, profile data survived,
or that rollback works. For cancellation, reboot requested, failure or
unexpected registration, capture the status and inspect the VM before any
retry; do not report PASS. Inspect the seeded profile, paint/Undo, real
Explorer and cold rollback separately using the [checklist](windows-cutover-rehearsal.md).
Repeat on a clean snapshot for zh-CN as well as en-US. Do not use this lane
for NSIS, portable packages, or to claim an untouched stock v0.4.1 client
saw a candidate via its public feed. The production trigger, installed-profile
admission, other installer families and end-to-end signed VM evidence remain
release gates.
