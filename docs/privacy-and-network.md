# Privacy and internet access

FolderPainter does not require an account and does not include analytics or crash telemetry. Colors, the designer, saved icons, starter artwork, and bundled symbols work offline.

## What stays on this computer

Your saved icons, designs, collections, preferences, and history are stored locally. Installed copies use `%LocalAppData%\com.folderpainter.app`; portable copies use their own `data` folder. FolderPainter also writes icon settings to folders you choose to customize. Exporting a pack creates a file for you to share if you choose.

## When the app connects

- **Community Gallery:** When you enable a source, FolderPainter can fetch its catalog and artwork directly from GitHub. Preview fetching depends on your source settings. Previously cached artwork can be available offline. The gallery does not upload your folder paths, saved icons, or library to its providers.
- **Check for updates:** A manual check contacts GitHub Releases. In v0.5.2 and later, startup checks do the same when **Settings → General → Check for updates on startup** is enabled. These checks do not send your library or folder paths.
- **Explorer:** The Windows shell extension uses local menu data and icons, not an internet service.

See [community artwork and credits](third-party-assets.md) for the original sources and their terms.
