import { describe, expect, it, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  LanguageProvider,
  SUPPORTED_LANGUAGES,
  normalizeLanguage,
  useLanguage,
} from "../../lib/i18n";

describe("Multi-language i18n registry and lazy loading", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("normalizes regional BCP-47 tags to supported languages", () => {
    expect(SUPPORTED_LANGUAGES).toHaveLength(10);
    expect(normalizeLanguage("zh-TW")).toBe("zh-TW");
    expect(normalizeLanguage("zh-HK")).toBe("zh-TW");
    expect(normalizeLanguage("zh-Hant-MO")).toBe("zh-TW");
    expect(normalizeLanguage("zh-CN")).toBe("zh-CN");
    expect(normalizeLanguage("zh-Hans-SG")).toBe("zh-CN");
    expect(normalizeLanguage("zh")).toBe("zh-CN");
    expect(normalizeLanguage("ja-JP")).toBe("ja");
    expect(normalizeLanguage("ko_KR")).toBe("ko");
    expect(normalizeLanguage("es-MX")).toBe("es");
    expect(normalizeLanguage("fr-CA")).toBe("fr");
    expect(normalizeLanguage("de-AT")).toBe("de");
    expect(normalizeLanguage("pt")).toBe("pt-BR");
    expect(normalizeLanguage("pt-BR")).toBe("pt-BR");
    expect(normalizeLanguage("ru-RU")).toBe("ru");
    expect(normalizeLanguage("it-IT")).toBe("en");
    expect(normalizeLanguage(null)).toBe("en");
  });

  it("lazy-loads a non-English dictionary and updates documentElement.lang", async () => {
    const user = userEvent.setup();

    function SwitcherProbe() {
      const { language, setLanguage, t } = useLanguage();
      return (
        <div>
          <span data-testid="active-lang">{language}</span>
          <span data-testid="settings-label">{t("Settings")}</span>
          <button type="button" onClick={() => setLanguage("ja")}>
            Switch JA
          </button>
          <button type="button" onClick={() => setLanguage("de")}>
            Switch DE
          </button>
          <button type="button" onClick={() => setLanguage("ru")}>
            Switch RU
          </button>
        </div>
      );
    }

    render(
      <LanguageProvider>
        <SwitcherProbe />
      </LanguageProvider>
    );

    expect(screen.getByTestId("settings-label")).toHaveTextContent("Settings");

    await user.click(screen.getByRole("button", { name: "Switch JA" }));
    await waitFor(() => {
      expect(screen.getByTestId("active-lang")).toHaveTextContent("ja");
      expect(document.documentElement.lang).toBe("ja");
      expect(screen.getByTestId("settings-label")).not.toHaveTextContent("Settings");
    });

    await user.click(screen.getByRole("button", { name: "Switch DE" }));
    await waitFor(() => {
      expect(screen.getByTestId("active-lang")).toHaveTextContent("de");
      expect(document.documentElement.lang).toBe("de");
      expect(screen.getByTestId("settings-label")).toHaveTextContent("Einstellungen");
    });

    await user.click(screen.getByRole("button", { name: "Switch RU" }));
    await waitFor(() => {
      expect(screen.getByTestId("active-lang")).toHaveTextContent("ru");
      expect(document.documentElement.lang).toBe("ru");
      expect(screen.getByTestId("settings-label")).toHaveTextContent("Настройки");
    });
  });
});
