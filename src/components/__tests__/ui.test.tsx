import { useState } from "react";
import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { LanguageProvider, useLanguage } from "../../lib/i18n";
import { zh } from "../../lib/zh";
import type {
  ContextMenuCustomizationState,
  ContextMenuStatus,
  LibraryCollection,
  LibraryIconView,
  LibrarySettings,
} from "../../lib/types";

const invokeMocks = vi.hoisted(() => ({
  libraryGetSettings: vi.fn(),
  librarySaveSettings: vi.fn(),
  getPortableStatus: vi.fn(),
  libraryGetCacheStats: vi.fn(),
  libraryClearDisposableCache: vi.fn(),
  libraryListCollections: vi.fn(),
  libraryQueryIcons: vi.fn(),
  libraryDeleteIcons: vi.fn(),
  libraryGetDeletionImpact: vi.fn(),
  librarySetFavorites: vi.fn(),
  librarySetIconPinned: vi.fn(),
  libraryRenameIcon: vi.fn(),
  libraryCreateCollection: vi.fn(),
  libraryUpdateCollection: vi.fn(),
  libraryDeleteCollection: vi.fn(),
  libraryReorderCollections: vi.fn(),
  libraryAddToCollection: vi.fn(),
  libraryRemoveFromCollection: vi.fn(),
  libraryMoveBetweenCollections: vi.fn(),
  libraryPreviewImport: vi.fn(),
  libraryBulkImport: vi.fn(),
  libraryCancelImport: vi.fn(),
  libraryDiscoverLegacyIcons: vi.fn(),
  libraryImportLegacyIcons: vi.fn(),
  libraryBrowseCatalog: vi.fn(),
  librarySaveCatalogItem: vi.fn(),
  librarySaveDesignedIcon: vi.fn(),
  librarySetProviderPreferences: vi.fn(),
  listSystemFonts: vi.fn(),
  generateDesignedIcon: vi.fn(),
  getIconPreviewDataUrl: vi.fn(),
  selectImageDialog: vi.fn(),
  selectImportFilesDialog: vi.fn(),
  selectImportFolderDialog: vi.fn(),
  packDetachIcon: vi.fn(),
  packBrowseCommunity: vi.fn(),
  packListBuiltin: vi.fn(),
  packListInstalled: vi.fn(),
  packPreviewArchive: vi.fn(),
  packInstallArchive: vi.fn(),
  packCancelInstall: vi.fn(),
  packInspectExport: vi.fn(),
  packExportArchive: vi.fn(),
  packInstallBuiltin: vi.fn(),
  packInstallCommunity: vi.fn(),
  packSetState: vi.fn(),
  packUninstall: vi.fn(),
  selectCommunityIndexDialog: vi.fn(),
  selectPackFileDialog: vi.fn(),
  savePackExportDialog: vi.fn(),
  onlineListIconSets: vi.fn(),
  onlineSearchIcons: vi.fn(),
  fetchCollections: vi.fn(),
  fetchIcons: vi.fn(),
  clearIconCache: vi.fn(),
  librarySaveGalleryIcon: vi.fn(),
  librarySaveColorIcon: vi.fn(),
  generateColorIcon: vi.fn(),
  downloadGalleryCollectionOffline: vi.fn(),
  cancelOfflinePackDownload: vi.fn(),
  listOfflineDownloadedCollections: vi.fn(),
  deleteOfflineDownloadedCollection: vi.fn(),
  downloadIconifySetOffline: vi.fn(),
  listOfflineIconifySets: vi.fn(),
  deleteOfflineIconifySet: vi.fn(),
  selectOfflinePackRootDialog: vi.fn(),
  generateIcon: vi.fn(),
  getContextMenuStatus: vi.fn(),
  getContextMenuCustomization: vi.fn(),
  setContextMenuMode: vi.fn(),
  saveContextMenuCustomization: vi.fn(),
  reorderPinnedMenuIcons: vi.fn(),
  unpinMissingMenuIcons: vi.fn(),
  refreshExplorerShell: vi.fn(),
}));

vi.mock("../../lib/invoke", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/invoke")>();
  return {
    ...actual,
    ...invokeMocks,
  };
});

vi.mock("../../lib/vectorIconRender", async () => {
  const actual = await vi.importActual<typeof import("../../lib/vectorIconRender")>(
    "../../lib/vectorIconRender"
  );
  return {
    ...actual,
    loadOfflineCatalog: vi.fn(async () => ({
      categories: ["ui"],
      sources: ["lucide"],
      icons: [
        {
          id: "lucide-star",
          name: "Star",
          prefix: "lucide",
          category: "ui",
          tags: ["favorite"],
          body: '<path d="M12 2l3 7h7l-5.5 4 2 7L12 16l-6.5 4 2-7L2 9h7z" />',
          viewBox: "0 0 24 24",
        },
      ],
    })),
  };
});

import { Modal } from "../Modal";
import { SettingsModal } from "../SettingsModal";
import { IconDesignerTab } from "../IconDesignerTab";
import { MyLibraryTab } from "../MyLibraryTab";
import { IconLibraryTab } from "../IconLibraryTab";
import { ContextMenuModal } from "../ContextMenuModal";
import { PackImportModal } from "../PackModals";
import { ColorWheel } from "../ColorWheel";

function makeSettings(overrides: Partial<LibrarySettings> = {}): LibrarySettings {
  return {
    default_workspace: "presets",
    disable_all_online_providers: false,
    hide_builtin_collections: false,
    hide_online_collections: false,
    community_catalog_url: null,
    language: "en",
    theme: "light",
    auto_check_updates: true,
    confirm_before_destructive: true,
    default_import_recursive: false,
    default_skip_duplicates: true,
    reduced_motion: false,
    high_contrast_focus: false,
    hide_legacy_discovery_banner: false,
    ...overrides,
  };
}

function makeIcon(overrides: Partial<LibraryIconView> = {}): LibraryIconView {
  return {
    id: "icon-1",
    asset_id: "asset-1",
    display_name: "Work Icon",
    source_type: "imported_ico",
    provider_id: "local",
    attribution: null,
    is_favorite: false,
    pinned_order: null,
    preview_data_url: "data:image/png;base64,iVBORw0KGgo=",
    file_path: "C:\\Icons\\work.ico",
    sha256: "abc123def4567890",
    byte_size: 2048,
    variant_count: 3,
    max_dimension: 256,
    preserved_original_ico: true,
    is_legacy_preserved: false,
    source_format: "ico",
    use_count: 1,
    last_used_at: 1700000000,
    created_at: 1700000000,
    updated_at: 1700000000,
    collection_ids: [],
    design_json: null,
    file_exists: true,
    ...overrides,
  };
}

function makeContextStatus(): ContextMenuStatus {
  return {
    mode: "classic",
    classic_enabled: true,
    win11_modern_enabled: false,
    classic_opt_out: false,
    win11_supported: true,
    developer_mode_enabled: true,
    has_msix_artifacts: false,
    exe_path: "C:\\Program Files\\FolderPainter\\folderpainter.exe",
    version: "0.2.5",
    health_warning: null,
    missing_pinned_count: 0,
  };
}

function makeContextCustomization(): ContextMenuCustomizationState {
  return {
    config: {
      section_order: [
        { id: "pinned", enabled: true, label: "Pinned" },
        { id: "presets", enabled: true, label: "Colors" },
      ],
      max_pinned_icons: 6,
      max_favorite_icons: 6,
      max_recent_icons: 4,
      sync_favorites_to_menu: true,
      enabled_presets: [],
      include_restore_action: true,
      include_open_app_action: true,
      include_import_action: true,
      custom_pin_titles: {},
      menu_title: "FolderPainter",
    },
    pinned_icons: [],
    missing_pinned_icons: [],
    favorite_icons: [],
    recent_icons: [],
    eligible_icons: [],
    preset_colors: [],
  };
}

beforeEach(() => {
  invokeMocks.libraryGetSettings.mockResolvedValue(makeSettings());
  invokeMocks.librarySaveSettings.mockResolvedValue(makeSettings());
  invokeMocks.getPortableStatus.mockResolvedValue({
    is_portable: false,
    ini_path: null,
    data_root: "C:\\Users\\Demo\\AppData\\Local\\com.folderpainter.app",
  });
  invokeMocks.libraryGetCacheStats.mockResolvedValue({
    removed_bytes: 4096,
    removed_files: 3,
    preserved_library_assets: 12,
  });
  invokeMocks.libraryClearDisposableCache.mockResolvedValue({
    removed_bytes: 4096,
    removed_files: 3,
    preserved_library_assets: 12,
  });
  invokeMocks.libraryListCollections.mockResolvedValue([]);
  invokeMocks.libraryQueryIcons.mockResolvedValue([]);
  invokeMocks.libraryDiscoverLegacyIcons.mockResolvedValue({
    total_found: 0,
    already_in_library_count: 0,
    eligible_new_count: 0,
    unverified_cache_count: 0,
    items: [],
  });
  invokeMocks.libraryDeleteIcons.mockResolvedValue({
    deleted_metadata_count: 1,
    purged_files_count: 0,
    preserved_files_count: 1,
  });
  invokeMocks.listSystemFonts.mockResolvedValue(["Segoe UI", "Consolas"]);
  invokeMocks.libraryBrowseCatalog.mockResolvedValue({
    providers: [],
    collections: [],
    items: [],
    notices: [],
  });
  invokeMocks.packListBuiltin.mockResolvedValue([]);
  invokeMocks.packListInstalled.mockResolvedValue([]);
  invokeMocks.packBrowseCommunity.mockResolvedValue({
    entries: [],
    source_label: "Default",
    notice: null,
  });
  invokeMocks.onlineListIconSets.mockResolvedValue([]);
  invokeMocks.listOfflineDownloadedCollections.mockResolvedValue([]);
  invokeMocks.listOfflineIconifySets.mockResolvedValue([]);
  invokeMocks.deleteOfflineDownloadedCollection.mockResolvedValue(undefined);
  invokeMocks.deleteOfflineIconifySet.mockResolvedValue(undefined);
  invokeMocks.selectOfflinePackRootDialog.mockResolvedValue(null);
  invokeMocks.fetchCollections.mockResolvedValue({
    total: 1,
    collections: [{ id: "dev", title: "Developer" }],
  });
  invokeMocks.fetchIcons.mockResolvedValue({
    offset: 0,
    limit: 100,
    total: 1,
    items: [
      {
        id: "gallery-1",
        name: "Code Folder",
        collectionId: "dev",
        assets: [{ size: 256, url: "https://example.com/icon.png" }],
      },
    ],
  });
  invokeMocks.getContextMenuStatus.mockResolvedValue(makeContextStatus());
  invokeMocks.getContextMenuCustomization.mockResolvedValue(makeContextCustomization());
});

describe("Modal accessibility and focus management", () => {
  it("traps Tab focus, enforces canClose on Escape, and restores trigger focus", async () => {
    const user = userEvent.setup();

    function ModalHarness({ canClose }: { canClose: boolean }) {
      const [open, setOpen] = useState(false);
      return (
        <div>
          <button type="button" onClick={() => setOpen(true)}>
            Trigger Modal
          </button>
          <Modal
            isOpen={open}
            canClose={canClose}
            onClose={() => setOpen(false)}
            labelledBy="test-modal-title"
          >
            <h2 id="test-modal-title">Test Dialog</h2>
            <button type="button">First Control</button>
            <button type="button" onClick={() => setOpen(false)}>
              Last Control
            </button>
          </Modal>
        </div>
      );
    }

    const { rerender } = render(<ModalHarness canClose={false} />);
    const trigger = screen.getByRole("button", { name: "Trigger Modal" });
    await user.click(trigger);

    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveAttribute("aria-modal", "true");
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "First Control" })).toHaveFocus();
    });

    // canClose=false ignores Escape
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();

    // Tab forward then wrap from last -> first, and Shift+Tab from first -> last
    await user.tab();
    expect(screen.getByRole("button", { name: "Last Control" })).toHaveFocus();
    await user.tab();
    expect(screen.getByRole("button", { name: "First Control" })).toHaveFocus();
    await user.tab({ shift: true });
    expect(screen.getByRole("button", { name: "Last Control" })).toHaveFocus();

    // Re-enable closing and verify Escape closes + returns focus to trigger
    rerender(<ModalHarness canClose={true} />);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();
  });

  it("portals dialog into document.body to escape ancestor stacking contexts", () => {
    render(
      <div className="relative z-0 @container" data-testid="nested-stack">
        <Modal isOpen={true} onClose={vi.fn()} labelledBy="portal-modal-title">
          <h2 id="portal-modal-title">Portaled Dialog</h2>
        </Modal>
      </div>
    );

    const dialog = screen.getByRole("dialog");
    expect(dialog.parentElement).toBe(document.body);
    expect(screen.getByTestId("nested-stack").contains(dialog)).toBe(false);
  });
});

describe("SettingsModal behavior", () => {
  it("previews theme and language then reverts both on Cancel, and guards Clear Cache", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    const onChangeThemePreference = vi.fn();
    const onSettingsChanged = vi.fn();
    const onShowStatus = vi.fn();

    render(
      <LanguageProvider>
        <SettingsModal
          isOpen={true}
          onClose={onClose}
          themePreference="light"
          onChangeThemePreference={onChangeThemePreference}
          onSettingsChanged={onSettingsChanged}
          onOpenContextMenuModal={vi.fn()}
          contextMenuActive={true}
          updateStatus={{ state: "idle" }}
          onCheckUpdatesNow={vi.fn()}
          onShowStatus={onShowStatus}
        />
      </LanguageProvider>
    );

    const dialog = await screen.findByRole("dialog");
    await waitFor(() => {
      expect(
        within(dialog).getByText("Disable online galleries and community icon providers")
      ).toBeInTheDocument();
    });

    // Confirm before destructive actions gates Clear Cache behind an inline prompt
    await user.click(within(dialog).getByRole("button", { name: "Clear Cache" }));
    expect(invokeMocks.libraryClearDisposableCache).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Confirm Clear" }));
    await waitFor(() => {
      expect(invokeMocks.libraryClearDisposableCache).toHaveBeenCalledTimes(1);
    });

    // Preview Dark theme and zh-CN language
    await user.click(within(dialog).getByRole("button", { name: "Dark" }));
    expect(onChangeThemePreference).toHaveBeenCalledWith("dark");

    await user.selectOptions(within(dialog).getByLabelText("Language"), "zh-CN");
    expect(screen.getByRole("heading", { name: zh["Settings"] })).toBeInTheDocument();

    // Cancel must revert both previewed theme and language without saving
    await user.click(within(dialog).getByRole("button", { name: zh["Cancel"] }));
    expect(onChangeThemePreference).toHaveBeenLastCalledWith("light");
    expect(invokeMocks.librarySaveSettings).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("displays Portable Mode indicator and ini path when running in portable mode", async () => {
    invokeMocks.getPortableStatus.mockResolvedValue({
      is_portable: true,
      ini_path: "E:\\FolderPainter\\portable.ini",
      data_root: "E:\\FolderPainter\\data",
    });

    render(
      <LanguageProvider>
        <SettingsModal
          isOpen={true}
          onClose={vi.fn()}
          themePreference="light"
          onChangeThemePreference={vi.fn()}
          onSettingsChanged={vi.fn()}
          onOpenContextMenuModal={vi.fn()}
          contextMenuActive={false}
          updateStatus={{ state: "idle" }}
          onCheckUpdatesNow={vi.fn()}
          onShowStatus={vi.fn()}
        />
      </LanguageProvider>
    );

    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText("Portable Mode")).toBeInTheDocument();
    expect(within(dialog).getByText("E:\\FolderPainter\\portable.ini")).toBeInTheDocument();
  });
});

describe("IconDesignerTab accessibility and sticker filtering", () => {
  it("uses accessible tablist semantics and populates Unicode Emojis plus empty search recovery", async () => {
    const user = userEvent.setup();

    render(
      <LanguageProvider>
        <IconDesignerTab onSelectDesignedIcon={vi.fn()} onShowStatus={vi.fn()} />
      </LanguageProvider>
    );

    const tablist = screen.getByRole("tablist", { name: "Designer tools" });
    const tabs = within(tablist).getAllByRole("tab");
    expect(tabs).toHaveLength(5);
    expect(tabs[0]).toHaveAttribute("aria-selected", "true");

    const stickerTab = within(tablist).getByRole("tab", { name: /Sticker/i });
    await user.click(stickerTab);
    expect(stickerTab).toHaveAttribute("aria-selected", "true");

    // Switching category filter to "unicode" must keep Unicode emojis visible
    const categorySelect = screen.getByLabelText("All Built-in Collections");
    await user.selectOptions(categorySelect, "unicode");
    expect(screen.getByText("Smileys & Emotion")).toBeInTheDocument();
    expect(screen.queryByText("No stickers match your search")).not.toBeInTheDocument();

    // Non-matching search triggers clear recovery empty state
    const searchInput = screen.getByPlaceholderText("Search stickers (e.g. cat, star, approved)...");
    await user.type(searchInput, "zzzz_nonexistent_token");
    expect(screen.getByText("No stickers match your search")).toBeInTheDocument();
    const clearButtons = screen.getAllByRole("button", { name: "Clear search" });
    await user.click(clearButtons[clearButtons.length - 1]);
    expect(screen.getByText("Smileys & Emotion")).toBeInTheDocument();
  });

  it("preserves an attached cover photo across parent re-renders when loadedDesign has an unstable onShowStatus", async () => {
    const user = userEvent.setup();
    invokeMocks.selectImageDialog.mockResolvedValue("C:\\Images\\cover.jpg");
    invokeMocks.getIconPreviewDataUrl.mockResolvedValue("data:image/png;base64,iVBORw0KGgo=");

    const loadedDesign = {
      name: "Custom Folder",
      designJson: JSON.stringify({
        version: 1,
        hue: 44,
        saturation: 0.98,
        lightness: 0.725,
        selectedEmoji: "⚗️",
      }),
      nonce: 1,
    };

    function DesignerParentHarness() {
      const [, setStatus] = useState<{ text: string; type: string } | null>(null);
      const [parentTick, setParentTick] = useState(0);
      return (
        <LanguageProvider>
          <button type="button" onClick={() => setParentTick((n) => n + 1)}>
            Re-render Parent {parentTick}
          </button>
          <IconDesignerTab
            loadedDesign={loadedDesign}
            onSelectDesignedIcon={vi.fn()}
            onShowStatus={(msg) => setStatus(msg)}
          />
        </LanguageProvider>
      );
    }

    render(<DesignerParentHarness />);

    const tablist = screen.getByRole("tablist", { name: "Designer tools" });
    await user.click(within(tablist).getByRole("tab", { name: /Cover Photo/i }));
    await user.click(screen.getByRole("button", { name: /Choose a Picture/i }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Change Picture/i })).toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: /Re-render Parent/i }));
    expect(screen.getByRole("button", { name: /Change Picture/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remove Cover" })).toBeInTheDocument();
  });

  it("shows an error status via onShowStatus when attaching a cover image fails", async () => {
    const user = userEvent.setup();
    const onShowStatus = vi.fn();
    invokeMocks.selectImageDialog.mockResolvedValue("C:\\Images\\broken.jpg");
    invokeMocks.getIconPreviewDataUrl.mockRejectedValue("Failed to read icon file: invalid header");

    render(
      <LanguageProvider>
        <IconDesignerTab onSelectDesignedIcon={vi.fn()} onShowStatus={onShowStatus} />
      </LanguageProvider>
    );

    const tablist = screen.getByRole("tablist", { name: "Designer tools" });
    await user.click(within(tablist).getByRole("tab", { name: /Cover Photo/i }));
    await user.click(screen.getByRole("button", { name: /Choose a Picture/i }));

    await waitFor(() => {
      expect(onShowStatus).toHaveBeenCalledWith({
        text: "Failed to read icon file: invalid header",
        type: "error",
      });
    });
  });

  it("attaches a dropped image as Cover Photo when droppedImagePath is provided", async () => {
    const onConsumeDroppedImage = vi.fn();
    invokeMocks.getIconPreviewDataUrl.mockResolvedValue("data:image/png;base64,iVBORw0KGgo=");

    render(
      <LanguageProvider>
        <IconDesignerTab
          onSelectDesignedIcon={vi.fn()}
          onShowStatus={vi.fn()}
          droppedImagePath={{ path: "C:\\Images\\dropped.jpg", nonce: 1 }}
          onConsumeDroppedImage={onConsumeDroppedImage}
        />
      </LanguageProvider>
    );

    await waitFor(() => {
      expect(invokeMocks.getIconPreviewDataUrl).toHaveBeenCalledWith("C:\\Images\\dropped.jpg");
      expect(screen.getByRole("button", { name: /Change Picture/i })).toBeInTheDocument();
      expect(onConsumeDroppedImage).toHaveBeenCalledTimes(1);
    });
  });
});

describe("MyLibraryTab keyboard grid, missing files, and destructive confirmation bypass", () => {
  it("navigates grid with keyboard, shows Missing badge/recovery, and respects confirmBeforeDestructive=false", async () => {
    const user = userEvent.setup();
    const collections: LibraryCollection[] = [
      {
        id: "col-1",
        name: "Dev",
        description: "Developer folders",
        sort_order: 0,
        icon_count: 2,
        created_at: 1,
        updated_at: 1,
      },
    ];
    const icons: LibraryIconView[] = [
      makeIcon({ id: "ic-1", display_name: "Alpha", file_path: "C:\\Icons\\alpha.ico" }),
      makeIcon({ id: "ic-2", display_name: "Beta", file_path: "C:\\Icons\\beta.ico" }),
      makeIcon({
        id: "ic-3",
        display_name: "Ghost",
        file_path: "C:\\Icons\\ghost.ico",
        file_exists: false,
      }),
    ];
    invokeMocks.libraryListCollections.mockResolvedValue(collections);
    invokeMocks.libraryQueryIcons.mockResolvedValue(icons);

    const onSelectIcon = vi.fn();
    const onShowStatus = vi.fn();

    render(
      <LanguageProvider>
        <MyLibraryTab
          selectedIconPath={null}
          onSelectIcon={onSelectIcon}
          onShowStatus={onShowStatus}
          droppedImportPaths={[]}
          onConsumeDroppedPaths={vi.fn()}
          refreshToken={0}
          confirmBeforeDestructive={false}
        />
      </LanguageProvider>
    );

    const cards = await waitFor(() => {
      const found = document.querySelectorAll<HTMLElement>("[data-icon-card]");
      expect(found.length).toBe(3);
      return found;
    });

    // Missing file badge is shown on Ghost card
    expect(within(cards[2]).getByText("Missing")).toBeInTheDocument();

    // Keyboard navigation: focus card 0, End jumps to card 2 (missing -> opens details drawer), Home back to card 0, Space selects
    cards[0].focus();
    await user.keyboard("{End}");
    expect(screen.getByText("Icon file on disk is missing or inaccessible.")).toBeInTheDocument();

    const removeMissingBtn = screen.getByRole("button", { name: "Remove missing entry" });
    await user.click(removeMissingBtn);
    await waitFor(() => {
      expect(invokeMocks.libraryDeleteIcons).toHaveBeenCalledWith(["ic-3"], false);
    });

    invokeMocks.libraryDeleteIcons.mockClear();
    cards[0].focus();
    await user.keyboard("{ArrowRight}");
    expect(onSelectIcon).toHaveBeenCalledWith("C:\\Icons\\beta.ico", expect.any(String));
    await user.keyboard(" ");
    expect(screen.getByText("1 selected")).toBeInTheDocument();

    // confirmBeforeDestructive=false removes metadata directly with purgeFiles=false and skips impact modal
    await user.click(screen.getByRole("button", { name: "Delete Icons" }));
    await waitFor(() => {
      expect(invokeMocks.libraryGetDeletionImpact).not.toHaveBeenCalled();
      expect(invokeMocks.libraryDeleteIcons).toHaveBeenCalledWith(["ic-2"], false);
    });
  });
});

describe("IconLibraryTab offline gallery access and zh-CN modal rendering", () => {
  it("gates Community Gallery behind disable_all_online_providers until opted in", async () => {
    invokeMocks.libraryGetSettings.mockResolvedValue(
      makeSettings({ disable_all_online_providers: true })
    );

    render(
      <LanguageProvider>
        <IconLibraryTab
          onSavedToLibrary={vi.fn()}
          onShowStatus={vi.fn()}
        />
      </LanguageProvider>
    );

    const galleryBtn = await screen.findByRole("button", { name: "Community Gallery" });
    expect(galleryBtn).toBeEnabled();
    expect(await screen.findByText("Online Galleries Are Off")).toBeInTheDocument();
    expect(invokeMocks.fetchCollections).not.toHaveBeenCalled();
    expect(invokeMocks.fetchIcons).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Turn On Online Galleries" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Online Sets/i })).not.toBeInTheDocument();
  });

  it("renders creator credits, expandable contributors, source repo, and license underneath each collection", async () => {
    const user = userEvent.setup();
    const contributors = [
      { name: "JangOetama", url: "https://github.com/JangOetama" },
      { name: "iop666", url: "https://github.com/iop666" },
      { name: "DedZet", url: "https://github.com/DedZet" },
      { name: "SodaCodeSave", url: "https://github.com/SodaCodeSave" },
      { name: "729dhs", url: "https://github.com/icon11-community" },
      { name: "nouvist", url: "https://github.com/nouvist" },
    ];
    invokeMocks.fetchCollections.mockResolvedValue({
      total: 1,
      collections: [
        {
          id: "folder11-design",
          title: "Design",
          author: contributors[0],
          contributors,
          source_name: "icon11-community/Folder11",
          source_url: "https://github.com/icon11-community/Folder11",
          license_note: "Personal use only (permission pending)",
          icon_count: 1,
        },
      ],
    });
    invokeMocks.fetchIcons.mockResolvedValue({
      offset: 0,
      limit: 100,
      total: 1,
      items: [
        {
          id: "f11-1",
          name: "Blender Alt",
          collectionId: "folder11-design",
          library: "Design",
          assets: [{ size: 256, url: "https://raw.githubusercontent.com/icon11-community/Folder-Ico/main/ico/blender_alt.ico" }],
          preview_url: "https://raw.githubusercontent.com/icon11-community/Folder-Ico/main/ico/blender_alt.ico",
          author: { name: "iop666", url: "https://github.com/iop666" },
          source_name: "icon11-community/Folder11",
          license_note: "Personal use only (permission pending)",
        },
      ],
    });
    invokeMocks.librarySaveGalleryIcon.mockResolvedValue({
      icon: {
        id: "saved-1",
        file_path: "C:\\cache\\blender.ico",
        display_name: "Blender Alt",
        preview_data_url: "data:image/png;base64,AAAA",
      },
      deduplicated_asset: false,
      already_in_collection: false,
    });

    render(
      <LanguageProvider>
        <IconLibraryTab
          onSavedToLibrary={vi.fn()}
          onShowStatus={vi.fn()}
        />
      </LanguageProvider>
    );

    const footer = await screen.findByTestId("collection-credits-folder11-design");
    const section = footer.closest("section");
    expect(section).not.toBeNull();
    expect(section?.lastElementChild).toBe(footer);
    expect(within(footer).getByText("JangOetama")).toBeInTheDocument();
    expect(within(footer).getByText("icon11-community/Folder11")).toBeInTheDocument();
    expect(within(footer).getByText("Personal use only (permission pending)")).toBeInTheDocument();
    expect(within(footer).queryByText("nouvist")).not.toBeInTheDocument();

    await user.click(within(footer).getByRole("button", { name: "+1 more" }));
    expect(within(footer).getByText("nouvist")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Save to My Icons: Blender Alt" }));
    await waitFor(() => {
      expect(invokeMocks.librarySaveGalleryIcon).toHaveBeenCalledWith(
        "https://raw.githubusercontent.com/icon11-community/Folder-Ico/main/ico/blender_alt.ico",
        "Blender Alt",
        "By iop666 (icon11-community/Folder11)",
        null
      );
    });
  });

  it("renders ContextMenuModal and PackImportModal in zh-CN when language is zh-CN", async () => {
    localStorage.setItem("folderpainter_language", "zh-CN");

    function ZhLanguageBoot() {
      const { language } = useLanguage();
      expect(language).toBe("zh-CN");
      return (
        <>
          <ContextMenuModal isOpen={true} onClose={vi.fn()} />
          <PackImportModal
            isOpen={true}
            initialArchivePath={null}
            collections={[]}
            onClose={vi.fn()}
            onInstalled={vi.fn()}
            onShowStatus={vi.fn()}
          />
        </>
      );
    }

    render(
      <LanguageProvider>
        <ZhLanguageBoot />
      </LanguageProvider>
    );

    expect(zh["Explorer Context Menu"]).toBeTruthy();
    expect(zh["Explorer Context Menu"]).not.toBe("Explorer Context Menu");
    await waitFor(() => {
      expect(screen.getByText(zh["Explorer Context Menu"])).toBeInTheDocument();
      expect(screen.getByRole("button", { name: zh["Install Pack"] })).toBeInTheDocument();
    });
  });

  it("downloads Community Gallery collections locally and browses downloaded collections while Offline Lock is enabled", async () => {
    const user = userEvent.setup();
    invokeMocks.libraryGetSettings.mockResolvedValue(
      makeSettings({ disable_all_online_providers: true })
    );
    invokeMocks.listOfflineDownloadedCollections.mockResolvedValue([
      {
        collection_id: "folder11-design",
        title: "Design",
        folder_path: "D:\\Icons\\offline_packs\\Design",
        source_name: "icon11-community/Folder11",
        source_url: "https://github.com/icon11-community/Folder11",
        license_note: "Personal use only (permission pending)",
        contributors: [{ name: "JangOetama", url: "https://github.com/JangOetama" }],
        downloaded_at: 1700000000,
        icon_count: 1,
        icons: [
          {
            id: "f11-1",
            name: "Blender Alt",
            file_name: "Blender Alt.ico",
            file_path: "D:\\Icons\\offline_packs\\Design\\Blender Alt.ico",
            preview_data_url: "data:image/png;base64,iVBORw0KGgo=",
          },
        ],
      },
    ]);

    const onSelectIcon = vi.fn();
    render(
      <LanguageProvider>
        <IconLibraryTab
          onSelectIcon={onSelectIcon}
          onSavedToLibrary={vi.fn()}
          onShowStatus={vi.fn()}
        />
      </LanguageProvider>
    );

    expect(await screen.findByText("Downloaded Offline Collections")).toBeInTheDocument();
    expect(screen.getByText("Blender Alt")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Blender Alt/i }));
    expect(onSelectIcon).toHaveBeenCalledWith(
      "D:\\Icons\\offline_packs\\Design\\Blender Alt.ico",
      "data:image/png;base64,iVBORw0KGgo="
    );
  });
});

describe("ColorWheel HEX/RGB input and saved color collection", () => {
  it("syncs HEX and RGB inputs bidirectionally and saves colors into a Saved Colors collection", async () => {
    const user = userEvent.setup();
    const savedCol: LibraryCollection = {
      id: "col-saved-colors",
      name: "Saved Colors",
      description: "Custom HEX and RGB folder colors",
      sort_order: 0,
      icon_count: 1,
      created_at: 1,
      updated_at: 1,
    };
    const savedIcon = makeIcon({
      id: "color-1",
      display_name: "Emerald",
      source_type: "generated_color",
      file_path: "C:\\Icons\\emerald.ico",
      collection_ids: ["col-saved-colors"],
      design_json: JSON.stringify({ version: 1, hue: 160, saturation: 0.84, lightness: 0.39 }),
    });
    invokeMocks.libraryListCollections.mockResolvedValueOnce([]).mockResolvedValue([savedCol]);
    invokeMocks.libraryQueryIcons.mockResolvedValueOnce([]).mockResolvedValue([savedIcon]);
    invokeMocks.libraryCreateCollection.mockResolvedValue(savedCol);
    invokeMocks.librarySaveColorIcon.mockResolvedValue({
      icon: savedIcon,
      deduplicated_asset: false,
      already_in_collection: false,
    });

    render(
      <LanguageProvider>
        <ColorWheel onSelectIcon={vi.fn()} onSavedToLibrary={vi.fn()} onShowStatus={vi.fn()} />
      </LanguageProvider>
    );

    const hexInput = await screen.findByLabelText("HEX color");
    await user.clear(hexInput);
    await user.type(hexInput, "#2563EB");

    expect(screen.getByLabelText("Red")).toHaveValue(37);
    expect(screen.getByLabelText("Green")).toHaveValue(99);
    expect(screen.getByLabelText("Blue")).toHaveValue(235);

    const redInput = screen.getByLabelText("Red");
    const greenInput = screen.getByLabelText("Green");
    const blueInput = screen.getByLabelText("Blue");
    await user.clear(redInput);
    await user.type(redInput, "16");
    await user.clear(greenInput);
    await user.type(greenInput, "185");
    await user.clear(blueInput);
    await user.type(blueInput, "129");

    expect(hexInput).toHaveValue("#10B981");

    const nameInput = screen.getByPlaceholderText("Optional color name");
    await user.type(nameInput, "Emerald");
    await user.click(screen.getByRole("button", { name: "Save Color" }));

    await waitFor(() => {
      expect(invokeMocks.libraryCreateCollection).toHaveBeenCalledWith(
        "Saved Colors",
        expect.any(String)
      );
      expect(invokeMocks.librarySaveColorIcon).toHaveBeenCalledWith(
        "Emerald",
        expect.any(Number),
        expect.any(Number),
        expect.any(Number),
        "generated_color",
        "col-saved-colors"
      );
      expect(screen.getByText("Emerald")).toBeInTheDocument();
    });
  });
});

describe("MyLibraryTab standard multi-select", () => {
  it("supports Ctrl+Click, Shift+Click range, Ctrl+A, and Escape multi-selection in the icon grid", async () => {
    const user = userEvent.setup();
    const icons: LibraryIconView[] = [
      makeIcon({ id: "ms-1", display_name: "Alpha", file_path: "C:\\Icons\\alpha.ico" }),
      makeIcon({ id: "ms-2", display_name: "Beta", file_path: "C:\\Icons\\beta.ico" }),
      makeIcon({ id: "ms-3", display_name: "Gamma", file_path: "C:\\Icons\\gamma.ico" }),
      makeIcon({ id: "ms-4", display_name: "Delta", file_path: "C:\\Icons\\delta.ico" }),
    ];
    invokeMocks.libraryListCollections.mockResolvedValue([]);
    invokeMocks.libraryQueryIcons.mockResolvedValue(icons);

    const onSelectIcon = vi.fn();
    render(
      <LanguageProvider>
        <MyLibraryTab
          selectedIconPath={null}
          onSelectIcon={onSelectIcon}
          onShowStatus={vi.fn()}
          droppedImportPaths={[]}
          onConsumeDroppedPaths={vi.fn()}
          refreshToken={0}
          confirmBeforeDestructive={false}
        />
      </LanguageProvider>
    );

    const cards = await waitFor(() => {
      const found = document.querySelectorAll<HTMLElement>("[data-icon-card]");
      expect(found.length).toBe(4);
      return found;
    });

    await user.keyboard("{Control>}");
    await user.click(cards[0]);
    await user.click(cards[2]);
    await user.keyboard("{/Control}");

    expect(screen.getByText("2 selected")).toBeInTheDocument();
    expect(cards[0]).toHaveAttribute("aria-selected", "true");
    expect(cards[2]).toHaveAttribute("aria-selected", "true");
    expect(cards[1]).toHaveAttribute("aria-selected", "false");

    await user.click(cards[1]);
    expect(screen.queryByText(/selected/)).not.toBeInTheDocument();
    expect(onSelectIcon).toHaveBeenCalledWith("C:\\Icons\\beta.ico", expect.any(String));

    await user.keyboard("{Shift>}");
    await user.click(cards[3]);
    await user.keyboard("{/Shift}");

    expect(screen.getByText("3 selected")).toBeInTheDocument();
    expect(cards[0]).toHaveAttribute("aria-selected", "false");
    expect(cards[1]).toHaveAttribute("aria-selected", "true");
    expect(cards[2]).toHaveAttribute("aria-selected", "true");
    expect(cards[3]).toHaveAttribute("aria-selected", "true");

    cards[0].focus();
    await user.keyboard("{Escape}");
    expect(screen.queryByText(/selected/)).not.toBeInTheDocument();

    cards[0].focus();
    await user.keyboard("{Control>}a{/Control}");
    expect(screen.getByText("4 selected")).toBeInTheDocument();
  });
});

describe("MyLibraryTab direct collection import", () => {
  it("defaults destination collection to active collection, creates inline collection, and imports directly into it", async () => {
    const user = userEvent.setup();
    const initialCols: LibraryCollection[] = [
      {
        id: "col-proj",
        name: "Projects",
        description: "Work folders",
        sort_order: 0,
        icon_count: 1,
        created_at: 1,
        updated_at: 1,
      },
    ];
    const createdCol: LibraryCollection = {
      id: "col-client",
      name: "Client Branding",
      description: "",
      sort_order: 1,
      icon_count: 0,
      created_at: 2,
      updated_at: 2,
    };
    const icons: LibraryIconView[] = [
      makeIcon({
        id: "proj-1",
        display_name: "Repo",
        file_path: "C:\\Icons\\repo.ico",
        collection_ids: ["col-proj"],
      }),
    ];
    invokeMocks.libraryListCollections
      .mockResolvedValueOnce(initialCols)
      .mockResolvedValue([initialCols[0], createdCol]);
    invokeMocks.libraryQueryIcons.mockResolvedValue(icons);
    invokeMocks.libraryCreateCollection.mockResolvedValue(createdCol);
    invokeMocks.selectImportFilesDialog.mockResolvedValue(["C:\\temp\\brand.ico"]);
    invokeMocks.libraryPreviewImport.mockResolvedValue({
      items: [
        {
          source_path: "C:\\temp\\brand.ico",
          file_name: "brand.ico",
          detected_format: "ico",
          width: 256,
          height: 256,
          byte_size: 2048,
          valid: true,
          preserved_original_ico: true,
          is_duplicate: false,
          target_collection_hint: null,
          error: null,
        },
      ],
      warnings: [],
    });
    invokeMocks.libraryBulkImport.mockResolvedValue({
      total_discovered: 1,
      imported_count: 1,
      duplicate_count: 0,
      failed_count: 0,
      skipped_count: 0,
      cancelled: false,
      created_collections: [],
      items: [
        {
          source_path: "C:\\temp\\brand.ico",
          file_name: "brand.ico",
          status: "imported",
          icon_id: "new-brand-1",
          message: "Imported",
        },
      ],
      warnings: [],
    });

    render(
      <LanguageProvider>
        <MyLibraryTab
          selectedIconPath={null}
          onSelectIcon={vi.fn()}
          onShowStatus={vi.fn()}
          droppedImportPaths={[]}
          onConsumeDroppedPaths={vi.fn()}
          refreshToken={0}
        />
      </LanguageProvider>
    );

    const projButtons = await screen.findAllByRole("button", { name: /^Projects/i });
    await user.click(projButtons[0]);

    await user.click(await screen.findByRole("button", { name: "Import Here" }));

    const targetSelect = await screen.findByLabelText("Destination Collection");
    expect(targetSelect).toHaveValue("col-proj");

    await user.click(screen.getByRole("button", { name: "+ New Collection" }));
    await user.type(screen.getByPlaceholderText("Collection name"), "Client Branding");
    await user.click(screen.getByRole("button", { name: "Create" }));

    await waitFor(() => {
      expect(invokeMocks.libraryCreateCollection).toHaveBeenCalledWith("Client Branding", null);
      expect(targetSelect).toHaveValue("col-client");
    });

    await user.click(screen.getByRole("button", { name: /Select Files/i }));
    await user.click(await screen.findByRole("button", { name: /Import 1 Valid Item/i }));

    await waitFor(() => {
      expect(invokeMocks.libraryBulkImport).toHaveBeenCalledWith(
        expect.objectContaining({
          paths: ["C:\\temp\\brand.ico"],
          target_collection_id: "col-client",
        })
      );
    });
  });
});
