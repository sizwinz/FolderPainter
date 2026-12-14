import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { LanguageProvider } from "../../lib/i18n";
import type { LoadedDesignerContext } from "../../lib/types";

const invokeMocks = vi.hoisted(() => ({
  generateDesignedIcon: vi.fn(),
  librarySaveDesignedIcon: vi.fn(),
  libraryUpdateDesignedIcon: vi.fn(),
  listSystemFonts: vi.fn(),
  getIconPreviewDataUrl: vi.fn(),
  selectImageDialog: vi.fn(),
  selectFolderDialog: vi.fn(),
  selectFoldersDialog: vi.fn(),
  getFolderCurrentDesign: vi.fn(),
  getFolderCurrentIconPreview: vi.fn(),
  applyIcon: vi.fn(),
  applyIconBatch: vi.fn(),
  restoreIcon: vi.fn(),
  restoreIconBatch: vi.fn(),
  getUndoState: vi.fn(),
  getDefaultFolderPreview: vi.fn(),
  takeLaunchFolder: vi.fn(),
  takeLaunchImportFolder: vi.fn(),
  getContextMenuStatus: vi.fn(),
  libraryGetSettings: vi.fn(),
  listPresetColors: vi.fn(),
  generateColorIcon: vi.fn(),
  setWindowTheme: vi.fn(),
  libraryListCollections: vi.fn(),
  libraryCreateCollection: vi.fn(),
  libraryUpdateCollection: vi.fn(),
  libraryDeleteCollection: vi.fn(),
  libraryReorderCollections: vi.fn(),
  libraryQueryIcons: vi.fn(),
  libraryDiscoverLegacyIcons: vi.fn(),
  packListInstalled: vi.fn(),
  packListBuiltin: vi.fn(),
  selectImportFilesDialog: vi.fn(),
  selectImportFolderDialog: vi.fn(),
  libraryPreviewImport: vi.fn(),
}));

vi.mock("../../lib/invoke", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/invoke")>();
  return {
    ...actual,
    ...invokeMocks,
  };
});

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: vi.fn(async () => () => {}),
  }),
}));

vi.mock("../../hooks/useUpdater", () => ({
  useUpdater: () => ({
    status: "idle",
    updateInfo: null,
    error: null,
    checkForUpdates: vi.fn(async () => {}),
    downloadAndInstall: vi.fn(async () => {}),
    dismissUpdate: vi.fn(),
  }),
}));

import App from "../../App";
import { IconDesignerTab } from "../IconDesignerTab";

describe("Editable folder designs UI", () => {
  beforeEach(() => {
    invokeMocks.listSystemFonts.mockResolvedValue(["Arial", "Segoe UI"]);
    invokeMocks.getDefaultFolderPreview.mockResolvedValue("data:image/png;base64,default");
    invokeMocks.takeLaunchFolder.mockResolvedValue(null);
    invokeMocks.takeLaunchImportFolder.mockResolvedValue(null);
    invokeMocks.getContextMenuStatus.mockResolvedValue({ mode: "off", available: true });
    invokeMocks.libraryGetSettings.mockResolvedValue({
      default_workspace: "presets",
      disable_all_online_providers: false,
      hide_builtin_collections: false,
      hide_online_collections: false,
      language: "en",
      theme: "system",
      auto_check_updates: false,
      confirm_before_destructive: true,
      default_import_recursive: false,
      default_skip_duplicates: true,
      reduced_motion: false,
      high_contrast_focus: false,
      hide_legacy_discovery_banner: false,
    });
    invokeMocks.listPresetColors.mockResolvedValue([]);
    invokeMocks.setWindowTheme.mockResolvedValue(undefined);
    invokeMocks.libraryListCollections.mockResolvedValue([]);
    invokeMocks.libraryQueryIcons.mockResolvedValue([]);
    invokeMocks.libraryDiscoverLegacyIcons.mockResolvedValue({
      items: [],
      total_discovered: 0,
      auto_color_count: 0,
    });
    invokeMocks.packListInstalled.mockResolvedValue([]);
    invokeMocks.packListBuiltin.mockResolvedValue([]);
    invokeMocks.getUndoState.mockResolvedValue({
      can_undo: false,
      can_redo: false,
      undo_count: 0,
      redo_count: 0,
      last_undo: null,
      last_redo: null,
      undo_stack: [],
      redo_stack: [],
      interrupted_operations: [],
      storage_warning: null,
    });
    invokeMocks.generateDesignedIcon.mockResolvedValue({
      icon_path: "C:\\data\\designed_icons\\design_v3_abc.ico",
      preview_data_url: "data:image/png;base64,iVBORw0KGgo=",
    });
    invokeMocks.applyIcon.mockResolvedValue({
      operation_id: "op_1",
      status: "completed",
      succeeded: 1,
      failed: 0,
      skipped: 0,
      rolled_back: 0,
      cancelled: false,
      is_atomic: true,
      errors: [],
      error_summary: null,
    });
    invokeMocks.applyIconBatch.mockResolvedValue({
      operation_id: "op_batch_1",
      status: "completed",
      succeeded: 2,
      failed: 0,
      skipped: 0,
      rolled_back: 0,
      cancelled: false,
      is_atomic: true,
      errors: [],
      error_summary: null,
    });
    invokeMocks.restoreIconBatch.mockResolvedValue({
      operation_id: "op_batch_restore_1",
      status: "completed",
      succeeded: 2,
      failed: 0,
      skipped: 0,
      rolled_back: 0,
      cancelled: false,
      is_atomic: true,
      errors: [],
      error_summary: null,
    });
    invokeMocks.librarySaveDesignedIcon.mockResolvedValue({
      icon: {
        id: "lib_new_copy",
        asset_id: "asset_new",
        display_name: "Saved Copy",
        source_type: "designed",
        provider_id: "local-library",
        is_favorite: false,
        file_path: "C:\\data\\library_assets\\new.ico",
        sha256: "newsha",
        byte_size: 100,
        variant_count: 4,
        max_dimension: 256,
        preserved_original_ico: false,
        is_legacy_preserved: false,
        source_format: "ico",
        use_count: 0,
        created_at: 1,
        updated_at: 1,
        collection_ids: [],
        design_json: "{}",
        file_exists: true,
      },
      deduplicated_asset: false,
      already_in_collection: false,
    });
    invokeMocks.libraryUpdateDesignedIcon.mockResolvedValue({
      icon: {
        id: "lib_123",
        asset_id: "asset_updated",
        display_name: "Team Folder",
        source_type: "designed",
        provider_id: "local-library",
        is_favorite: false,
        file_path: "C:\\data\\library_assets\\updated.ico",
        sha256: "updatedsha",
        byte_size: 100,
        variant_count: 4,
        max_dimension: 256,
        preserved_original_ico: false,
        is_legacy_preserved: false,
        source_format: "ico",
        use_count: 0,
        created_at: 1,
        updated_at: 2,
        collection_ids: [],
        design_json: "{}",
        file_exists: true,
      },
      deduplicated_asset: false,
      already_in_collection: false,
    });
  });

  it("restores all designer properties including null stickerTintHex and supports Update Saved Design vs Save as New Copy", async () => {
    const user = userEvent.setup();
    const fullDoc = {
      version: 1,
      hue: 192,
      saturation: 0.64,
      lightness: 0.42,
      customCoverPath: "C:\\data\\design_assets\\cover123.png",
      coverDataUrl: "data:image/png;base64,coverdata",
      coverFitMode: "contain",
      coverScale: 1.35,
      coverOffsetX: 12,
      coverOffsetY: -8,
      selectedVectorId: "rocket",
      selectedEmoji: null,
      customStickerPath: null,
      customStickerDataUrl: null,
      stickerScale: 0.62,
      stickerOffsetX: -14,
      stickerOffsetY: 18,
      stickerOpacity: 0.85,
      stickerTintHex: null,
      badgeText: "SRC",
      badgeFont: "Segoe UI",
      badgeBold: false,
      badgeItalic: true,
      badgeColor: "#112233",
      badgeScale: 42,
      badgeOffsetX: 6,
      badgeOffsetY: -10,
      showBase: true,
      showCover: false,
      showSticker: true,
      showText: true,
    };

    const loadedDesign: LoadedDesignerContext = {
      name: "Team Folder",
      designJson: JSON.stringify(fullDoc),
      nonce: 1,
      libraryIconId: "lib_123",
      libraryIconName: "Team Folder",
      isFlattenedFallback: false,
    };

    const onSelectDesignedIcon = vi.fn();
    const onSavedToLibrary = vi.fn();

    render(
      <LanguageProvider>
        <IconDesignerTab
          onSelectDesignedIcon={onSelectDesignedIcon}
          onSavedToLibrary={onSavedToLibrary}
          loadedDesign={loadedDesign}
        />
      </LanguageProvider>
    );

    const updateBtn = await screen.findByRole("button", { name: /Update Saved Design/i });
    const copyBtn = screen.getByRole("button", { name: /Save as New Copy/i });
    expect(updateBtn).toBeInTheDocument();
    expect(copyBtn).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Use This Icon/i }));
    await waitFor(() => expect(onSelectDesignedIcon).toHaveBeenCalled());
    const stagedMeta = onSelectDesignedIcon.mock.calls[0][2];
    expect(stagedMeta).toBeDefined();
    const stagedDoc = JSON.parse(stagedMeta.designJson);
    expect(stagedDoc).toMatchObject({
      hue: 192,
      saturation: 0.64,
      lightness: 0.42,
      customCoverPath: "C:\\data\\design_assets\\cover123.png",
      coverFitMode: "contain",
      coverScale: 1.35,
      coverOffsetX: 12,
      coverOffsetY: -8,
      selectedVectorId: "rocket",
      stickerScale: 0.62,
      stickerOffsetX: -14,
      stickerOffsetY: 18,
      stickerOpacity: 0.85,
      stickerTintHex: null,
      badgeText: "SRC",
      badgeFont: "Segoe UI",
      badgeBold: false,
      badgeItalic: true,
      badgeColor: "#112233",
      badgeScale: 42,
      badgeOffsetX: 6,
      badgeOffsetY: -10,
      showBase: true,
      showCover: false,
      showSticker: true,
      showText: true,
    });

    await user.click(updateBtn);
    await waitFor(() =>
      expect(invokeMocks.libraryUpdateDesignedIcon).toHaveBeenCalledWith(
        "lib_123",
        "Team Folder",
        expect.anything(),
        expect.any(String)
      )
    );
    expect(invokeMocks.librarySaveDesignedIcon).not.toHaveBeenCalled();

    await user.click(copyBtn);
    await waitFor(() => expect(invokeMocks.librarySaveDesignedIcon).toHaveBeenCalled());
  });

  it("reopens a folder's persisted editable design via Edit Current Design, edits one property, and reapplies", async () => {
    const user = userEvent.setup();
    const savedDoc = JSON.stringify({
      version: 1,
      hue: 210,
      saturation: 0.8,
      lightness: 0.5,
      badgeText: "DOCS",
      showBase: true,
      showCover: false,
      showSticker: false,
      showText: true,
      stickerTintHex: null,
    });

    invokeMocks.selectFoldersDialog.mockResolvedValueOnce(["D:\\Work\\Docs"]);
    invokeMocks.getFolderCurrentDesign.mockResolvedValue({
      has_custom_icon: true,
      icon_path: "C:\\data\\designed_icons\\design_v3_old.ico",
      resolved_icon_path: "C:\\data\\designed_icons\\design_v3_old.ico",
      preview_data_url: "data:image/png;base64,oldpreview",
      ico_sha256: "oldsha",
      has_editable_design: true,
      design_json: savedDoc,
      source_icon_id: null,
      source_icon_name: null,
      is_library_icon_current: false,
    });

    render(
      <LanguageProvider>
        <App />
      </LanguageProvider>
    );

    const chooseFolderBtn = await screen.findByRole("button", { name: /Choose Folder/i });
    await user.click(chooseFolderBtn);

    const editBtn = await screen.findByRole("button", { name: /Edit Current Design/i });
    await user.click(editBtn);

    await screen.findByRole("tab", { name: /Text/i });
    expect(screen.queryByRole("button", { name: /Update Saved Design/i })).not.toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: /Text/i }));
    const textInput = screen.getByLabelText(/Text & emoji/i);
    expect(textInput).toHaveValue("DOCS");
    await user.clear(textInput);
    await user.type(textInput, "PROD");

    await user.click(screen.getByRole("button", { name: /Use This Icon/i }));
    await waitFor(() => expect(invokeMocks.generateDesignedIcon).toHaveBeenCalled());

    const paintBtn = await screen.findByRole("button", { name: /^Paint Folder$/i });
    await user.click(paintBtn);

    await waitFor(() =>
      expect(invokeMocks.applyIcon).toHaveBeenCalledWith(
        "D:\\Work\\Docs",
        "C:\\data\\designed_icons\\design_v3_abc.ico",
        false,
        false,
        expect.stringContaining('"badgeText":"PROD"'),
        null
      )
    );
  });

  it("offers a clearly labeled flattened-image fallback modal for legacy icons without metadata", async () => {
    const user = userEvent.setup();
    invokeMocks.selectFoldersDialog.mockResolvedValueOnce(["D:\\LegacyFolder"]);
    invokeMocks.getFolderCurrentDesign.mockResolvedValue({
      has_custom_icon: true,
      icon_path: "C:\\Windows\\System32\\shell32.dll,4",
      resolved_icon_path: "C:\\Windows\\System32\\shell32.dll",
      preview_data_url: "data:image/png;base64,legacyicon",
      ico_sha256: null,
      has_editable_design: false,
      design_json: null,
      source_icon_id: null,
      source_icon_name: null,
      is_library_icon_current: false,
    });

    render(
      <LanguageProvider>
        <App />
      </LanguageProvider>
    );

    await user.click(await screen.findByRole("button", { name: /Choose Folder/i }));
    await user.click(await screen.findByRole("button", { name: /Edit Current Design/i }));

    expect(
      await screen.findByRole("heading", { name: /Original Design Layers Not Available/i })
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /Open Flattened-Image Fallback/i })
    );

    expect(
      await screen.findByText(/Flattened-image fallback: original layer metadata was not saved/i)
    ).toBeInTheDocument();
  });
});

describe("Batch folder selection UI", () => {
  beforeEach(() => {
    invokeMocks.getDefaultFolderPreview.mockResolvedValue("data:image/png;base64,default");
    invokeMocks.takeLaunchFolder.mockResolvedValue(null);
    invokeMocks.takeLaunchImportFolder.mockResolvedValue(null);
    invokeMocks.getContextMenuStatus.mockResolvedValue({ mode: "off", available: true });
    invokeMocks.libraryGetSettings.mockResolvedValue({
      default_workspace: "presets",
      disable_all_online_providers: false,
      hide_builtin_collections: false,
      hide_online_collections: false,
      language: "en",
      theme: "system",
      auto_check_updates: false,
      confirm_before_destructive: true,
      default_import_recursive: false,
      default_skip_duplicates: true,
      reduced_motion: false,
      high_contrast_focus: false,
      hide_legacy_discovery_banner: false,
    });
    invokeMocks.setWindowTheme.mockResolvedValue(undefined);
    invokeMocks.listPresetColors.mockResolvedValue([]);
    invokeMocks.libraryListCollections.mockResolvedValue([]);
    invokeMocks.libraryQueryIcons.mockResolvedValue([]);
    invokeMocks.libraryDiscoverLegacyIcons.mockResolvedValue({
      items: [],
      total_discovered: 0,
      auto_color_count: 0,
    });
    invokeMocks.packListInstalled.mockResolvedValue([]);
    invokeMocks.packListBuiltin.mockResolvedValue([]);
    invokeMocks.getUndoState.mockResolvedValue({
      can_undo: false,
      can_redo: false,
      undo_count: 0,
      redo_count: 0,
      last_undo: null,
      last_redo: null,
      undo_stack: [],
      redo_stack: [],
      interrupted_operations: [],
      storage_warning: null,
    });
    invokeMocks.applyIconBatch.mockResolvedValue({
      operation_id: "op_batch_1",
      status: "completed",
      succeeded: 2,
      failed: 0,
      skipped: 0,
      rolled_back: 0,
      cancelled: false,
      is_atomic: true,
      errors: [],
      error_summary: null,
    });
  });

  it("selects multiple target folders, removes one, and applies icon via applyIconBatch", async () => {
    const user = userEvent.setup();
    invokeMocks.selectFoldersDialog.mockResolvedValueOnce([
      "D:\\Work\\Alpha",
      "D:\\Work\\Beta",
      "D:\\Work\\Gamma",
    ]);
    invokeMocks.listPresetColors.mockResolvedValue([
      {
        name: "Ocean Blue",
        hex: "#2563EB",
        hue: 217,
        saturation: 0.91,
        lightness: 0.6,
      },
    ]);
    invokeMocks.generateColorIcon.mockResolvedValue({
      icon_path: "C:\\data\\color_ocean.ico",
      preview_data_url: "data:image/png;base64,ocean",
    });
    invokeMocks.getFolderCurrentDesign.mockResolvedValue({
      has_custom_icon: false,
      icon_path: null,
      resolved_icon_path: null,
      preview_data_url: null,
      ico_sha256: null,
      has_editable_design: false,
      design_json: null,
      source_icon_id: null,
      source_icon_name: null,
      is_library_icon_current: false,
    });

    render(
      <LanguageProvider>
        <App />
      </LanguageProvider>
    );

    await user.click(await screen.findByRole("button", { name: /Choose Folder/i }));

    expect(await screen.findByText("3 folders selected")).toBeInTheDocument();
    expect(screen.getByText("Alpha")).toBeInTheDocument();
    expect(screen.getByText("Beta")).toBeInTheDocument();
    expect(screen.getByText("Gamma")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Remove D:\\Work\\Gamma" }));
    expect(screen.getByText("2 folders selected")).toBeInTheDocument();
    expect(screen.queryByText("Gamma")).not.toBeInTheDocument();

    await user.click(await screen.findByTitle("Ocean Blue (#2563EB)"));
    const paintBtn = await screen.findByRole("button", { name: /Paint 2 Folders/i });
    await user.click(paintBtn);

    await waitFor(() => {
      expect(invokeMocks.applyIconBatch).toHaveBeenCalledWith(
        ["D:\\Work\\Alpha", "D:\\Work\\Beta"],
        "C:\\data\\color_ocean.ico",
        false,
        false,
        expect.any(String),
        null
      );
    });
  });

  it("provides resizable preview, icon grid sizing controls, right-hand Collections panel, and prominent import controls", async () => {
    const user = userEvent.setup();
    invokeMocks.libraryListCollections.mockResolvedValue([
      {
        id: "col-work",
        name: "Work",
        description: "Office folders",
        sort_order: 0,
        icon_count: 1,
        created_at: 1,
        updated_at: 1,
      },
    ]);
    invokeMocks.listPresetColors.mockResolvedValue([
      {
        name: "Cobalt",
        hex: "#2563EB",
        hue: 217,
        saturation: 0.91,
        lightness: 0.6,
      },
    ]);
    invokeMocks.selectImportFilesDialog.mockResolvedValue(["D:\\Icons\\custom.ico"]);
    invokeMocks.libraryPreviewImport.mockResolvedValue({
      items: [
        {
          source_path: "D:\\Icons\\custom.ico",
          file_name: "custom.ico",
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

    render(
      <LanguageProvider>
        <App />
      </LanguageProvider>
    );

    const panel = await screen.findByRole("complementary", { name: "Collections Panel" });
    expect(panel).toBeInTheDocument();
    expect(panel).toHaveTextContent("Work");

    expect(screen.getByRole("button", { name: "Import Files" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Import Folder" })).toBeInTheDocument();

    const previewImg = screen.getByAltText("Selected folder preview");
    const previewSizeSlider = screen.getByLabelText("Preview size");
    expect(previewSizeSlider).toBeInTheDocument();

    const initialWidth = previewImg.style.width;
    await user.click(screen.getByRole("button", { name: "Large Preview" }));
    expect(previewImg.style.width).not.toBe(initialWidth);

    const gridContainer = document.querySelector<HTMLElement>("[data-icon-grid]");
    expect(gridContainer).not.toBeNull();
    expect(gridContainer!.style.gridTemplateColumns).toContain("minmax(");
    const prevGridTemplate = gridContainer!.style.gridTemplateColumns;
    await user.click(screen.getByRole("button", { name: "Large Grid Icons" }));
    expect(gridContainer!.style.gridTemplateColumns).not.toBe(prevGridTemplate);

    await user.click(panel.querySelector("button[data-collection-id='col-work']")!);
    await user.click(screen.getByRole("button", { name: "Import Files" }));

    const destSelect = await screen.findByLabelText("Destination Collection");
    expect(destSelect).toHaveValue("col-work");
  });
});
