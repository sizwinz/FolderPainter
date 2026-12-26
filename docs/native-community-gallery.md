# Native Community Gallery: reviewed Sameera source

> Historical review of the pinned artwork, not a guide to provider availability in current releases. See [current Community Gallery sources](third-party-assets.md#community-gallery).

**Scope.** This is the first approved source for the native Community Gallery. It is not the original catalog's full inventory, the 18 built-in folder designs, the 8,088 bundled Symbols, or an installable starter icon pack. The original v0.4.1 Community Gallery separately offered category browsing, search, previews and Save Offline from upstream GitHub sources. The native gallery restores that workflow for eligible artwork only; it never calls the older combined catalog loader.

## Pinned review

- Repository: [sameerasw/folder-icons](https://github.com/sameerasw/folder-icons). Reviewed revision: [55ad55d68d6ed8bd6de053cb34063e725dd05c9b](https://github.com/sameerasw/folder-icons/tree/55ad55d68d6ed8bd6de053cb34063e725dd05c9b).
- Upstream [CC0 1.0 Universal notice](https://github.com/sameerasw/folder-icons/blob/55ad55d68d6ed8bd6de053cb34063e725dd05c9b/LICENSE), Git blob `0e259d42c996742e9e3cba14c677129b2c1b6311`. The author's invitation to use the repository does not cover third-party marks, game textures or assets outside the publisher's rights.
- The complete upstream tree contained 519 unique root folder names and 38 drive names using the prior case-insensitive ICO/PNG stem pairing. **557 is the upstream candidate inventory, not an approval count.**
- **70 exact original source ICOs** in six native categories. Only the reviewed metadata ships. Each included ICO was cross-checked with the pinned Git tree's size and Git blob digest, reviewed as a rendered thumbnail for visible brand/character marks, decoded with the existing strict ICO parser and recorded by file byte length and SHA-256. The pinned manifest does not claim verification of every individual underlying right. Only reviewed generic designs are admitted; brand derivatives and unreviewed assets are excluded.
- The review excluded visible GitHub and Dropbox marks (including `numpad-macros.ico` and `drive-setup.ico`), withheld the drive-art base pending provenance review, and left non-RGBA decoder failures outside this strict remote path. Folder11 permission remains pending; Minecraft11's CC0 notice does not settle underlying artwork rights. No FolderIco endpoint or asset was added or restored.

## Network, offline and attribution

Open **Icons & Packs → Community**. Search and filters use shipped metadata. Visible, uncached Sameera cards load their artwork in the background from GitHub; cached cards show immediately. Visible reviewed artwork goes first, with at most one worker warming the following row and four workers total for that gallery. Persistent HTTP connections avoid a new client for every icon. Leaving the source or scrolling a tile out of range cancels queued work and ignores late results. A network failure does not block navigation or access to cached artwork. Hiding online collections disables new requests. Only the exact reviewed revision and paths under `raw.githubusercontent.com` can be fetched. Hosts, redirects, timeouts, size limits and SHA-256 are enforced in Rust; no user-supplied URLs, API tokens, cookies or search terms are sent. **View original** opens an upstream page only when chosen.

Save Offline remains available for a deliberately selected category. A tile's **Save to My Icons** action creates an independent library copy with source and license attribution. It does not paint a folder. To use the icon without saving it, select it and use the ordinary Apply and Undo workflow.

The [historical personal-testing design](https://github.com/sizwinz/FolderPainter/blob/b482eabf97799c4c14f690d3e6b3aa6febeae537/docs/maintainers/native-community-personal-testing.md) records Folder11 and Minecraft11 source pins, consent and cache restrictions for the earlier test builds. For current provider availability and terms, see [Community Gallery sources](third-party-assets.md#community-gallery).

The approved-source registry binds origin, revision, reviewed index, consent key, cache namespace and attribution together. Adding a provider requires its own reviewed manifest and licensing/asset evidence; neither a settings key nor a legacy cache can activate a held source. A future source update should revalidate and review exact asset paths rather than fetch a moving main branch or relax the existing strict pack/gallery parser.

This patch does not change the old Tauri application's online catalogs or release any installer. Neither the unapproved sources from legacy versions nor native installed Windows behavior are implied by the subset.
