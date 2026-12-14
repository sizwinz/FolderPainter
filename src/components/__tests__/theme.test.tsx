import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor, act, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMocks = vi.hoisted(() => ({
  setWindowTheme: vi.fn(async () => {}),
  libraryGetSettings: vi.fn(async () => ({
    default_workspace: "presets",
    disable_all_online_providers: true,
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
  })),
  libraryGetCacheStats: vi.fn(async () => ({
    removed_bytes: 0,
    removed_files: 0,
    preserved_library_assets: 0,
  })),
  librarySaveSettings: vi.fn(async () => {}),
}));

vi.mock("../../lib/invoke", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/invoke")>();
  return {
    ...actual,
    ...invokeMocks,
  };
});

import {
  THEME_STORAGE_KEY,
  normalizeThemePreference,
  useTheme,
} from "../../hooks/useTheme";
import { LanguageProvider } from "../../lib/i18n";
import { SettingsModal } from "../SettingsModal";

function ThemeProbe() {
  const {
    theme,
    themePreference,
    setThemePreference,
    previewThemePreference,
    clearThemePreview,
    toggleTheme,
  } = useTheme();

  return (
    <div>
      <span data-testid="resolved-theme">{theme}</span>
      <span data-testid="pref-theme">{themePreference}</span>
      <button type="button" onClick={toggleTheme}>
        Toggle
      </button>
      <button type="button" onClick={() => setThemePreference("system")}>
        Set System
      </button>
      <button type="button" onClick={() => previewThemePreference("dark")}>
        Preview Dark
      </button>
      <button type="button" onClick={clearThemePreview}>
        Cancel Preview
      </button>
    </div>
  );
}

describe("useTheme robustness", () => {
  let listeners: Array<(e: MediaQueryListEvent) => void> = [];
  let osIsDark = false;

  beforeEach(() => {
    listeners = [];
    osIsDark = false;
    document.documentElement.className = "";
    document.documentElement.style.colorScheme = "";
    delete document.documentElement.dataset.theme;
    localStorage.clear();

    let meta = document.querySelector('meta[name="color-scheme"]');
    if (!meta) {
      meta = document.createElement("meta");
      meta.setAttribute("name", "color-scheme");
      document.head.appendChild(meta);
    }
    meta.setAttribute("content", "light");

    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: vi.fn().mockImplementation((query: string) => ({
        get matches() {
          return query === "(prefers-color-scheme: dark)" ? osIsDark : false;
        },
        media: query,
        addEventListener: (_event: string, cb: (e: MediaQueryListEvent) => void) => {
          listeners.push(cb);
        },
        removeEventListener: (_event: string, cb: (e: MediaQueryListEvent) => void) => {
          listeners = listeners.filter((fn) => fn !== cb);
        },
        addListener: (cb: (e: MediaQueryListEvent) => void) => {
          listeners.push(cb);
        },
        removeListener: (cb: (e: MediaQueryListEvent) => void) => {
          listeners = listeners.filter((fn) => fn !== cb);
        },
        dispatchEvent: () => false,
      })),
    });
  });

  afterEach(() => {
    vi.clearAllMocks();
  });

  it("normalizes theme strings case-insensitively with whitespace trimming", () => {
    expect(normalizeThemePreference("DARK")).toBe("dark");
    expect(normalizeThemePreference("  System ")).toBe("system");
    expect(normalizeThemePreference("Light")).toBe("light");
    expect(normalizeThemePreference("unknown")).toBe("light");
    expect(normalizeThemePreference(null)).toBe("light");
  });

  it("syncs html class, data-theme, color-scheme, meta tag, and follows system changes", async () => {
    const user = userEvent.setup();
    render(<ThemeProbe />);

    expect(screen.getByTestId("resolved-theme")).toHaveTextContent("light");
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(document.documentElement.style.colorScheme).toBe("light");
    expect(
      document.querySelector('meta[name="color-scheme"]')?.getAttribute("content")
    ).toBe("light");

    await user.click(screen.getByRole("button", { name: "Set System" }));
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBe("system");
    expect(invokeMocks.setWindowTheme).toHaveBeenLastCalledWith("system");

    act(() => {
      osIsDark = true;
      for (const cb of listeners) {
        cb({ matches: true } as MediaQueryListEvent);
      }
    });

    await waitFor(() => {
      expect(screen.getByTestId("resolved-theme")).toHaveTextContent("dark");
      expect(document.documentElement.classList.contains("dark")).toBe(true);
      expect(document.documentElement.dataset.theme).toBe("dark");
      expect(document.documentElement.style.colorScheme).toBe("dark");
      expect(
        document.querySelector('meta[name="color-scheme"]')?.getAttribute("content")
      ).toBe("dark");
    });
  });

  it("previews theme changes without writing localStorage until committed", async () => {
    const user = userEvent.setup();
    render(<ThemeProbe />);

    await user.click(screen.getByRole("button", { name: "Preview Dark" }));
    expect(screen.getByTestId("resolved-theme")).toHaveTextContent("dark");
    expect(document.documentElement.classList.contains("dark")).toBe(true);
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBeNull();

    await user.click(screen.getByRole("button", { name: "Cancel Preview" }));
    expect(screen.getByTestId("resolved-theme")).toHaveTextContent("light");
    expect(document.documentElement.classList.contains("dark")).toBe(false);
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBeNull();
  });

  it("syncs with cross-window storage events and legacy matchMedia addListener", async () => {
    const legacyListeners: Array<(e: MediaQueryListEvent) => void> = [];
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: vi.fn().mockImplementation((query: string) => ({
        get matches() {
          return query === "(prefers-color-scheme: dark)" ? osIsDark : false;
        },
        media: query,
        addListener: (cb: (e: MediaQueryListEvent) => void) => {
          legacyListeners.push(cb);
        },
        removeListener: (cb: (e: MediaQueryListEvent) => void) => {
          const idx = legacyListeners.indexOf(cb);
          if (idx >= 0) legacyListeners.splice(idx, 1);
        },
        dispatchEvent: () => false,
      })),
    });

    const { unmount } = render(<ThemeProbe />);
    expect(legacyListeners.length).toBe(1);

    act(() => {
      localStorage.setItem(THEME_STORAGE_KEY, "system");
      window.dispatchEvent(
        new StorageEvent("storage", { key: THEME_STORAGE_KEY, newValue: "system" })
      );
    });

    expect(screen.getByTestId("pref-theme")).toHaveTextContent("system");

    act(() => {
      osIsDark = true;
      legacyListeners[0]({ matches: true } as MediaQueryListEvent);
    });

    await waitFor(() => {
      expect(screen.getByTestId("resolved-theme")).toHaveTextContent("dark");
      expect(document.documentElement.classList.contains("dark")).toBe(true);
    });

    unmount();
    expect(legacyListeners.length).toBe(0);
  });

  it("initializes SettingsModal theme from active prop instead of stale SQLite and separates preview from commit", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    const onChangeThemePreference = vi.fn();
    const onCommitThemePreference = vi.fn();
    const onClearThemePreview = vi.fn();
    const onSettingsChanged = vi.fn();

    invokeMocks.libraryGetSettings.mockResolvedValueOnce({
      default_workspace: "presets",
      disable_all_online_providers: true,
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
    });

    render(
      <LanguageProvider>
        <SettingsModal
          isOpen={true}
          onClose={onClose}
          themePreference="dark"
          onChangeThemePreference={onChangeThemePreference}
          onCommitThemePreference={onCommitThemePreference}
          onClearThemePreview={onClearThemePreview}
          onSettingsChanged={onSettingsChanged}
          onOpenContextMenuModal={vi.fn()}
          contextMenuActive={true}
          updateStatus={{ state: "idle" }}
          onCheckUpdatesNow={vi.fn()}
          onShowStatus={vi.fn()}
        />
      </LanguageProvider>
    );

    const dialog = await screen.findByRole("dialog");
    const themeGroup = await within(dialog).findByRole("group", { name: "Theme" });
    expect(within(themeGroup).getByRole("button", { name: "Dark" })).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(within(themeGroup).getByRole("button", { name: "Light" })).toHaveAttribute(
      "aria-pressed",
      "false"
    );

    await user.click(within(themeGroup).getByRole("button", { name: "Follow system" }));
    expect(onChangeThemePreference).toHaveBeenCalledWith("system");
    expect(onCommitThemePreference).not.toHaveBeenCalled();

    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(onClearThemePreview).toHaveBeenCalledTimes(1);
    expect(invokeMocks.librarySaveSettings).not.toHaveBeenCalled();
  });
});
