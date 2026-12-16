# Third-Party Artists & Upstream Icon Source Audit

Audit date: 2026-12-14

This document records every artist and vendor identified in FolderIco's catalog API (`win11`, `win10`, `win7`, and `stickers`), their verified upstream repositories, public contact channels, current licensing terms, and ready-to-send permission request templates for Step 2 outreach.

FolderPainter does not bundle, re-host, or redistribute any third-party binaries from these creators inside its MIT repository. Instead, the Community Gallery fetches metadata and assets directly on demand from the creators' public GitHub repositories (`raw.githubusercontent.com` and `api.github.com`), displays creator credits underneath every collection, and credits each individual contributor when an icon is saved to My Icons. FolderIco's own APIs (`api.folderico.com` and `static.folderico.com`) are not used.

## 1. Summary of All Artists in FolderIco's Catalog

| Catalog | Author / Vendor | Collections in FolderIco | Icons in FolderIco | Upstream Source | Upstream License | Status in FolderPainter |
| --- | --- | ---: | ---: | --- | --- | --- |
| `win11` | `JangOetama` (`icon11-community`) | 37 | 1,042 | [icon11-community/Folder11](https://github.com/icon11-community/Folder11) and [Folder-Ico](https://github.com/icon11-community/Folder-Ico) | No formal license (personal use disclaimer; Issue #214 precedent for non-trademarked designs) | Direct upstream fetch on demand (1,720 non-history, non-`dalps` icons across 24 categories); permission outreach pending |
| `win11` | `sameerasw` | 15 | 512 | [sameerasw/folder-icons](https://github.com/sameerasw/folder-icons) | `CC0-1.0` (added in `55ad55d`, 2026-12-16) | Approved via email (2026-12-16); direct upstream fetch on demand with repo + `sameerasw.com` credit |
| `win11` | `dalps` (Federico Dal Pio Luogo) | 1 (`minecraft`) | 52 | [dalps/minecraft11](https://github.com/dalps/minecraft11) | `CC0-1.0` (Mojang textures disclaimer) | Direct upstream fetch on demand (53 `.ico` files, including `sulfur-cube`); deduplicated against Folder11 |
| `win11` | `FolderIco` (Teorex) | 61 | 3,677 | Proprietary commercial service | Proprietary | Excluded (not fetched, bundled, or redistributed) |
| `win10` | `LasReinasDeIcons` | 150 | Not enumerated | [deviantart.com/lasreinasdeicons](https://www.deviantart.com/lasreinasdeicons) | Personal use only (fan art of copyrighted media franchises) | Excluded (no open API, non-redistributable fan art) |
| `win10` | `FolderIco` (Teorex) | 48 | Not enumerated | Proprietary commercial service | Proprietary | Excluded |
| `win7` | `FolderIco` (Teorex) | 46 | Not enumerated | Proprietary commercial service | Proprietary | Excluded |
| `stickers` | `FolderIco` (no author field) | 9 | Not enumerated | Proprietary emoji mirror | Unverified | Excluded |

### Key Attribution Gap Found in FolderIco

FolderIco attributed all 37 `Folder11` collections (1,042 icons) solely to `JangOetama` (and `minecraft` to `dalps`), omitting 62 other active contributors listed in upstream `Folder11.json`. FolderPainter fetches `Folder11.json` directly so every collection displays all contributing artists with links to their GitHub profiles, and every saved icon retains its exact individual creator name.

## 2. Contact Details & License Notes

### 2.1 icon11-community (`Folder11` / `Folder-Ico`)

- **Repositories:** `https://github.com/icon11-community/Folder11` (SVG source) and `https://github.com/icon11-community/Folder-Ico` (`Folder11.json` + compiled `.ico` files)
- **Primary maintainers:** `JangOetama` (`https://github.com/JangOetama`), `nouvist` (`https://github.com/nouvist`, website: `https://nouvist.my.id`)
- **Best contact channel:** GitHub issue on [icon11-community/Folder11/issues](https://github.com/icon11-community/Folder11/issues) tagging `@JangOetama` and `@nouvist`
- **License status:** No formal SPDX license file. The repository previously used MIT, which was removed (Issue #33) because many icons incorporate registered trademarks or branded logos. The README currently specifies personal use only.
- **Prior precedent:** In Issue #214 (AureaOS), co-maintainer `nouvist` (after consulting `JangOetama`) approved reuse, modification, and redistribution of non-trademarked base folder designs with attribution linking back to the repository, while explicitly excluding third-party logos and trademarks.

### 2.2 sameerasw (`sameerasw/folder-icons`)

- **Repository:** `https://github.com/sameerasw/folder-icons`
- **Website:** `https://www.sameerasw.com/icons/categories`
- **Contact email:** `mail@sameerasw.com`
- **Social / GitHub:** `https://github.com/sameerasw`, X/Twitter `@sameeraswdotcom`
- **License status:** `CC0-1.0` (Creative Commons Zero v1.0 Universal), added in commit `55ad55d` on `2026-12-16`. Explicit permission received via email on `2026-12-16` with request to credit the repo or `sameerasw.com`. Note: icons depict community contributions (`Pyncro`, `FadeMind`, `PonkoKobo`, `akshayatam`, `Arnab11`, `chandrakant07-agr`, `ionuttbara`); third-party brand logos remain subject to trademark considerations.
- **Website endpoint check (2026-12-16):** `https://www.sameerasw.com/icons/windows` fetches `https://raw.githubusercontent.com/sameerasw/folder-icons/main/PNGs/list.txt` (513 lines; no separate JSON API endpoint, and `ICO/list.txt` / `PNGs/drive_icons/list.txt` currently return `404`). FolderPainter continues to use the cached 24h GitHub tree endpoint until a static `index.json` or full `list.txt` covering `ICO/` and `drive_icons/` is available.
- **Upstream asset structure:** 512 `.ico` + 513 `.png` in root (`ICO/`, `PNGs/`), 38 `.ico` + 21 `.png` in `drive_icons/`, plus 27 `.ico` in `ICO/Archive/` (archived icons excluded by FolderPainter).

### 2.3 dalps (`dalps/minecraft11`)

- **Repository:** `https://github.com/dalps/minecraft11`
- **Website:** `https://dalp.io` / `https://m11.dalp.sh`
- **Contact email:** `dalpio23@gmail.com` (from public commit metadata)
- **GitHub:** `https://github.com/dalps`
- **License status:** `CC0-1.0` (`LICENSE` file in repo root). `README.md` includes a disclaimer that the icons are unofficial and that underlying Minecraft textures belong to Mojang.
- **Differences vs `Folder11.json`:** Upstream contains 53 `.ico` files (1 extra: `sulfur-cube`). `chest-trapped` in `Folder11.json` corresponds to `trapped-chest` in `dalps/minecraft11`.

### 2.4 LasReinasDeIcons (DeviantArt, Win10 only)

- **Profile:** `https://www.deviantart.com/lasreinasdeicons`
- **Contact channel:** DeviantArt inbox (direct message)
- **License status:** Fan art intended for personal desktop customization only. Their deviation descriptions explicitly disclaim ownership of underlying franchise artwork (Disney, Nintendo, etc.) and prohibit commercial use or unauthorized redistribution. Excluded from FolderPainter.

## 3. Complete `Folder11.json` Contributor Breakdown

Snapshot from `https://raw.githubusercontent.com/icon11-community/Folder-Ico/main/Folder11.json` on 2026-12-14:

- Total records: 1,822 (1,772 active + 50 `is_history: true` records)
- Active contributors: 64 unique creators (65 case-sensitive strings: `729dhs` and `729DHS` merged below)
- History-only contributors: 2 (`Kossay-Zemzem`, `TejasNarkhede`)

| Contributor | Active Icons | GitHub Link |
| --- | ---: | --- |
| `JangOetama` | 1,041 | https://github.com/JangOetama |
| `iop666` | 294 | https://github.com/iop666 |
| `dalps` | 52 | https://github.com/dalps |
| `DedZet` | 46 | https://github.com/DedZet |
| `SodaCodeSave` | 39 | https://github.com/SodaCodeSave |
| `729dhs` (incl. `729DHS`) | 31 | https://github.com/icon11-community |
| `nouvist` | 27 | https://github.com/nouvist |
| `SashaIr` | 20 | https://github.com/SashaIr |
| `danield4n13l` | 14 | https://github.com/danield4n13l |
| `HiSeatown` | 13 | https://github.com/HiSeatown |
| `DegreeQi` | 11 | https://github.com/DegreeQi |
| `NotRairakku` | 11 | https://github.com/NotRairakku |
| `summer-pigeon` | 10 | https://github.com/summer-pigeon |
| `Luscarvalho` | 10 | https://github.com/Luscarvalho |
| `snw-mint` | 9 | https://github.com/snw-mint |
| `sornay` | 9 | https://github.com/sornay |
| `SkylakeOfficial` | 8 | https://github.com/SkylakeOfficial |
| `VulshokBersrker` | 8 | https://github.com/VulshokBersrker |
| `just-a-hriday` | 7 | https://github.com/just-a-hriday |
| `tommyyangdev` | 7 | https://github.com/tommyyangdev |
| `Nelethor` | 6 | https://github.com/Nelethor |
| `Horiz21` | 6 | https://github.com/Horiz21 |
| `xmha97` | 6 | https://github.com/xmha97 |
| `Bookwormy` | 6 | https://github.com/Bookwormy |
| `healkeiser` | 5 | https://github.com/healkeiser |
| `baethovo` | 5 | https://github.com/baethovo |
| `mkacct` | 5 | https://github.com/mkacct |
| `Tairraos` | 4 | https://github.com/Tairraos |
| `CodingPupper3033` | 4 | https://github.com/CodingPupper3033 |
| `Nathan-Dane` | 4 | https://github.com/Nathan-Dane |
| `ropp5pop` | 3 | https://github.com/ropp5pop |
| `RobbinBob` | 3 | https://github.com/RobbinBob |
| `VoxelFloof` | 3 | https://github.com/VoxelFloof |
| `TylersApps` | 3 | https://github.com/TylersApps |
| `TimboJones` | 3 | https://github.com/icon11-community |
| `DamagedDingo` | 3 | https://github.com/DamagedDingo |
| `Robert-K` | 3 | https://github.com/Robert-K |
| `ForestVL` | 3 | https://github.com/ForestVL |
| `Quantodeluz` | 2 | https://github.com/Quantodeluz |
| `Gtt1229` | 2 | https://github.com/Gtt1229 |
| `BrianMacIntosh` | 2 | https://github.com/BrianMacIntosh |
| `kpmindes` | 2 | https://github.com/icon11-community |
| `Spyromaniac31` | 1 | https://github.com/Spyromaniac31 |
| `Daedalus3333` | 1 | https://github.com/Daedalus3333 |
| `steakjam` | 1 | https://github.com/steakjam |
| `wyfrj` | 1 | https://github.com/wyfrj |
| `D-Arora` | 1 | https://github.com/D-Arora |
| `RightDaytoSay` | 1 | https://github.com/RightDaytoSay |
| `hkrobotics` | 1 | https://github.com/hkrobotics |
| `fischldesu` | 1 | https://github.com/fischldesu |
| `garuhm` | 1 | https://github.com/garuhm |
| `MiningCow` | 1 | https://github.com/MiningCow |
| `mellowaxolotl` | 1 | https://github.com/mellowaxolotl |
| `lemon-sundae` | 1 | https://github.com/lemon-sundae |
| `lanlan3292` | 1 | https://github.com/lanlan3292 |
| `Xiaole Tao (xiaolet)` | 1 | https://github.com/icon11-community |
| `KonstantinosPrasinos` | 1 | https://github.com/KonstantinosPrasinos |
| `Kochaaa` | 1 | https://github.com/Kochaaa |
| `Knochi` | 1 | https://github.com/Knochi |
| `haozi04` | 1 | https://github.com/haozi04 |
| `joffroy59` | 1 | https://github.com/joffroy59 |
| `JacquesHumule` | 1 | https://github.com/JacquesHumule |
| `Feltlin` | 1 | https://github.com/Feltlin |
| `HeMing505` | 1 | https://github.com/HeMing505 |

History-only entries (`is_history: true`):

| Contributor | GitHub Link |
| --- | --- |
| `Kossay-Zemzem` | https://github.com/Kossay-Zemzem |
| `TejasNarkhede` | https://github.com/TejasNarkhede |

## 4. Permission Outreach Templates (Step 2)

Send these once you are ready to request explicit permission for direct fetching, caching, or optional redistribution. FolderPainter currently does not commit or re-host any third-party artwork.

### 4.1 GitHub Issue Template: `icon11-community/Folder11`

Target: `https://github.com/icon11-community/Folder11/issues/new`

Title: `Permission request: direct upstream browsing and attribution in FolderPainter`

```text
Hello @JangOetama and @nouvist,

I maintain FolderPainter (https://github.com/sizwinz/FolderPainter), a free, open-source (MIT) Windows desktop app for customizing folder icons locally.

We recently removed all calls to third-party mirrors (such as FolderIco's API) because we want to respect upstream creators directly and ensure every contributor receives proper credit.

Right now, FolderPainter does NOT bundle, copy, or re-host any Folder11 artwork in our repository. Instead, our Community Gallery reads Folder11.json and loads preview/icon assets directly from raw.githubusercontent.com/icon11-community/Folder-Ico on demand when a user browses the gallery, and displays clickable contributor credits and a link back to Folder11 underneath every collection (plus the exact individual author when a user saves an icon locally).

I saw your response in #214 regarding non-trademarked designs and attribution, and wanted to check with you directly:

1. Are you comfortable with FolderPainter linking to and fetching Folder11.json and .ico files directly from raw.githubusercontent.com on demand for personal desktop customization?
2. Would you prefer we exclude certain categories (for example, branded/trademarked logos) or limit default display to non-trademarked folder designs?
3. Are you satisfied with our attribution placement (contributor links + repository link underneath every collection + per-icon author saved into local metadata), or would you like specific wording?
4. If we ever create a standalone optional index mirror in the future, would explicit written permission be required separately?

Thank you and all Folder11 contributors for your work.

Best regards,
[Your Name]
FolderPainter Maintainer
```

### 4.2 Email Template: `sameerasw` (Approved 2026-12-16)

To: `mail@sameerasw.com`
Subject: `Permission request: crediting and loading sameerasw/folder-icons in FolderPainter`

```text
Hi Sameera,

I maintain FolderPainter (https://github.com/sizwinz/FolderPainter), a free, open-source (MIT) Windows app that helps users customize desktop folder icons locally.

We noticed your Windows 11 folder icons were previously surfaced through FolderIco's catalog, and we have removed all FolderIco API calls from FolderPainter to ensure creators are credited directly from their own repositories.

FolderPainter does NOT commit, bundle, or re-host any of your files in our repository. Currently, our Community Gallery queries your public GitHub tree (sameerasw/folder-icons) and loads images on demand directly from raw.githubusercontent.com, showing clickable credit to your GitHub profile and repository underneath every collection.

I would love to confirm your permission and preferences:

1. Are you okay with FolderPainter displaying and fetching your folder-icons directly from raw.githubusercontent.com on demand for personal desktop customization?
2. Should we keep linking only to GitHub, or would you also like us to link to https://www.sameerasw.com/icons/categories?
3. Are there any icons (for example, branded logos or specific files) you would like excluded, or would you prefer we remove sameerasw/folder-icons from FolderPainter altogether?

If you prefer not to have them listed, I will remove the integration promptly. Thank you for making such a great icon collection!

Best regards,
[Your Name]
FolderPainter Maintainer
```

### 4.3 Email Template: `dalps` (`minecraft11`)

To: `dalpio23@gmail.com`
Subject: `Heads-up and attribution check: minecraft11 in FolderPainter`

```text
Hi Federico,

I maintain FolderPainter (https://github.com/sizwinz/FolderPainter), a free, open-source (MIT) Windows app for customizing folder icons locally.

We removed all calls to FolderIco's API and switched our Community Gallery to load directly from creators' public GitHub repositories. Because dalps/minecraft11 is published under CC0-1.0, FolderPainter fetches metadata and .ico files directly on demand from raw.githubusercontent.com/dalps/minecraft11 (never re-hosted in our repo), displays your credit link and source repo link underneath the Minecraft collection, and notes your disclaimer that underlying textures belong to Mojang.

Please let me know if:
1. You would like any change to the credit wording or link (for example, also linking https://m11.dalp.sh).
2. You have any concerns about FolderPainter surfacing minecraft11 directly from GitHub for personal desktop customization.

Thank you for creating and sharing Minecraft11!

Best regards,
[Your Name]
FolderPainter Maintainer
```

### 4.4 Optional DeviantArt Note Template: `LasReinasDeIcons`

Target: `https://www.deviantart.com/lasreinasdeicons` (only if you choose to explore Win10 fan-art icon packs separately; currently excluded from FolderPainter due to copyrighted franchise imagery).

```text
Hello LasReinasDeIcons,

I maintain FolderPainter, a free open-source Windows folder icon tool (https://github.com/sizwinz/FolderPainter). We noticed your Win10 folder icon packs were listed inside FolderIco's catalog. We do not include or re-host your packs in FolderPainter because they are DeviantArt fan art intended for personal use.

If you ever want users pointed to your DeviantArt page as a credited creator directory link (without re-hosting any files), please let us know your preference.

Thank you for your work!
```
