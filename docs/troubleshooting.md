# Troubleshooting FolderPainter

## The folder still shows its old icon

Refresh File Explorer or close and reopen the folder's parent. Try applying to a normal local folder to rule out sync delays. Cloud storage can overwrite or delay folder icon settings.

## FolderPainter is missing from the right-click menu

On Windows 11, right-click the folder and select **Show more options**. If FolderPainter is missing there, open **Settings → Windows Explorer → Check Explorer status**, then try **Repair / Refresh…**. The portable version does not automatically add this menu. The top-level Windows 11 menu has separate [setup requirements](installation-and-updates.md#the-windows-11-top-level-menu).

## My download is blocked or the update check fails

Use the official GitHub release and follow the [download verification guide](installation-and-updates.md#verify-a-download). If the update check fails, you can check the [release page](https://github.com/sizwinz/FolderPainter/releases/latest) directly. Do not install a file with a mismatched checksum or disable Windows security.

## A recent operation was interrupted or Undo reports a conflict

Review the folders named in the message. If Windows or FolderPainter closed during a change, use the app's recovery prompt to review what finished before starting another change. If another app or a later action changed the same folder, cancel rather than overwriting it unless you intend to restore the older state.

## An image will not import

Try an actual ICO, PNG, JPEG, BMP, or WebP. Renaming a file to `.ico` does not convert it. Try importing one known-good file first if a folder import skips files.

Still stuck? [Open an issue](https://github.com/sizwinz/FolderPainter/issues) with your app version, Windows version, and what you tried. Remove any private paths or account details from screenshots.
