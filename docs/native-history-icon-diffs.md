# Native History icon comparisons

Compared with v0.4.1 (`79b34744067e1ca53de5ae44e686dc79c029ac12`). The
stable History modal showed one stored thumbnail per operation. The native
view now shows **Before → After**, both in the History list and per folder
under **Details**. The card shows the first recorded folder when it's a batch.
It never pretends every folder in that batch had the same previous icon.

- Apply and Redo show the original result direction. Undo (the current
  redo-stack entry) reverses the two recorded endpoints. This is the journal's
  recorded operation, not a new timeline of individual button clicks, a
  prediction about which files will be touched, or what Explorer shows now.
- The result comes from the stored operation preview. The original icon comes
  from the actual portable ICO bytes captured in the folder journal, or a
  previous journal preview with the recorded immutable design/ICO identity.
  A captured lack of a custom icon shows the normal folder icon. An absent
  original image, corrupt preview, unrecognized resource index, or unverified
  result stays unavailable. The view doesn't claim that a failed operation
  applied its requested icon. Older restores can lack original image bytes.
- The read-only preview worker decodes only stored, bounded PNG/ICO data.
  It never follows an original, applied, or target path in history, reads the
  folder's current icon, calls an online source, or changes the database.
  History cards use eight entries plus the next Redo; folder details process
  up to ten rows per page and keep reported errors first.
- Undo, Redo, Explorer handling, and storage/recovery policy are untouched.
  The comparison has an accessible Before/After description as well as the
  visible captions. A missing image doesn't block review or a safe action.

The isolated engine tests use actual tracked Apply → Undo → Redo, portable
Restore after the current ICO was removed, unknown/remote references,
oversized and invalid previews, and paging with failed/rolled-back rows. For
Windows acceptance, use a disposable folder tree and verify that the native
preview numbers and images match the observed Explorer state after applying
different icons, undoing/redoing, and restoring the default. Compare the first
folder card with Details for the other folders. Windows desktop and installed
upgrade are separate acceptance gates.
