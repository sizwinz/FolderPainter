# Install or update FolderPainter

FolderPainter v0.5 and later use the native desktop app. You do not need to install WebView2. The Windows downloads are for 64-bit Windows 10 (version 2004 or newer) and Windows 11.

## Install or use the portable version

Download from [GitHub Releases](https://github.com/sizwinz/FolderPainter/releases/latest).

- **Most people:** Run the file ending in `-setup.exe`.
- **MSI:** Use the `.msi` if you specifically need Windows Installer. Choose English (`en-US`) or Simplified Chinese (`zh-CN`) if both are offered.
- **Portable:** Extract the `-portable.zip` to a writable folder and open `FolderPainter.exe`. Move the extracted folder as a unit to keep your settings and icons. The portable library lives in the adjacent `data` folder, and the app does not automatically register the Classic Explorer menu in portable mode.

## Back up before upgrading

1. Close FolderPainter.
2. For an installed copy, open `%LocalAppData%\com.folderpainter.app` in File Explorer and copy that folder to a safe location. For a portable copy, back up its `data` folder.
3. Run the new installer of the same type you used before (setup EXE or MSI). If setup offers **Uninstall before installing**, leave **Delete application data** unchecked. For a portable upgrade, keep the old copy, extract the new version to a writable folder, and copy the backed-up `data` folder beside the new `portable.ini` before opening the new app.
4. Open FolderPainter and check **My Icons**, **History**, and your right-click menu.

## Check for updates

**Settings → About → Check for updates** checks GitHub Releases. v0.5.0 and v0.5.1 can notify you about a release but do not install it. In v0.5.2 and later, the app can also check at startup; you can turn that off in **Settings → General**.

**If an older version reports an updater signature error, use the official release page instead.** The update signing key changed after v0.5.1 was built. Existing copies still trust the old key. Back up first and follow the steps above for a one-time manual update. Do not disable Windows security, remove signature checks, or delete your library to get past the error.

The in-app installer uses the setup EXE. If you installed via MSI or use the portable ZIP, download the matching package from GitHub Releases instead.

## Verify a download

Use the official release page, not an unrelated download mirror. If the release lists `SHA256SUMS.txt`, compare the hash for your exact download:

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath '.\FolderPainter_0.5.0_x64-setup.exe'
```

A hash match checks that the downloaded file matches the published checksum. It does not establish Windows publisher trust. Windows SmartScreen and the app's updater signature are separate checks. Do not disable Windows security to run an installer; if the hash differs or the source is unclear, don't run it.

## The Windows 11 top-level menu

The standard right-click entry is under **Show more options**. The separate top-level menu requires a registered shell package. Use the standard entry unless you are testing or deploying that package.

See [troubleshooting](troubleshooting.md) for Explorer and update problems.
