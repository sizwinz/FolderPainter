import { useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { ArrowDownCircle, Loader2, Monitor, Moon, Sun, Wrench, X } from "lucide-react";
import type { StatusMessage } from "../hooks/useFolderIcon";
import type { ThemePreference } from "../hooks/useTheme";
import type { useUpdater } from "../hooks/useUpdater";
import { useLanguage } from "../lib/i18n";
import { getFolderMenuVisibility, setFolderMenuVisibility } from "../lib/invoke";
import { SelectMenu } from "./SelectMenu";

const ACTION = "inline-flex min-h-8 shrink-0 items-center justify-center gap-1.5 rounded-md border border-zinc-300 px-2.5 text-xs font-medium hover:bg-zinc-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800";
const ROW = "flex flex-wrap items-center justify-between gap-2 px-3 py-3";
const CARD = "divide-y divide-zinc-200 rounded-lg border border-zinc-200 bg-zinc-50/70 dark:divide-zinc-800 dark:border-zinc-800 dark:bg-zinc-900/60";
const THEMES = [["dark", "Dark", Moon], ["light", "Light", Sun], ["system", "Follow system", Monitor]] as const;

export function SettingsDialog({ onClose, theme, setTheme, updater, repair, repairing, repairDisabled, repairStatus }: {
  onClose: () => void;
  theme: ThemePreference;
  setTheme: (preference: ThemePreference) => void;
  updater: ReturnType<typeof useUpdater>;
  repair: () => void;
  repairing: boolean;
  repairDisabled: boolean;
  repairStatus: StatusMessage | null;
}) {
  const { t, language, setLanguage } = useLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const [version, setVersion] = useState("");
  const [menuVisible, setMenuVisible] = useState<boolean | null>();
  const [savingMenu, setSavingMenu] = useState(false);
  const [menuError, setMenuError] = useState(false);
  const { status } = updater;
  const checking = status.state === "checking";
  const downloading = status.state === "downloading";

  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    closeButton.current?.focus();
    let active = true;
    void getVersion().then((value) => { if (active) setVersion(value); })
      .catch((error) => console.error("Could not read the app version:", error));
    void getFolderMenuVisibility().then((value) => { if (active) setMenuVisible(value); })
      .catch(() => { if (active) setMenuError(true); });
    return () => { active = false; };
  }, []);

  const changeMenuVisibility = async (visible: boolean) => {
    const previous = menuVisible;
    setMenuVisible(visible);
    setSavingMenu(true);
    setMenuError(false);
    try {
      setMenuVisible(await setFolderMenuVisibility(visible));
    } catch {
      setMenuVisible(previous);
      setMenuError(true);
    } finally {
      setSavingMenu(false);
    }
  };

  return (
    <dialog ref={dialog} onClose={onClose} aria-labelledby="settings-title"
      className="m-auto max-h-[calc(100dvh-2rem)] w-[calc(100%-2rem)] max-w-lg overflow-y-auto rounded-2xl border border-zinc-200 bg-white text-zinc-900 shadow-xl backdrop:bg-black/50 dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-100">
      <header className="flex items-center justify-between gap-3 border-b border-zinc-200 px-4 py-3 dark:border-zinc-800">
        <h2 id="settings-title" className="text-base font-semibold">{t("Settings")}</h2>
        <button type="button" ref={closeButton} onClick={() => dialog.current?.close()}
          aria-label={t("Close")} title={t("Close")}
          className="grid size-8 place-items-center rounded-md text-zinc-600 hover:bg-zinc-100 dark:text-zinc-400 dark:hover:bg-zinc-800">
          <X className="size-4" aria-hidden />
        </button>
      </header>
      <div className="space-y-3 p-4 text-sm">
        <section className={CARD} aria-label={t("Appearance")}>
          <div className={ROW}>
            <span className="font-medium">{t("Language")}</span>
            <SelectMenu label={t("Language")} value={language} onChange={setLanguage} className="min-h-8 min-w-24"
              options={[{ value: "en", label: "English", lang: "en" }, { value: "zh-CN", label: "简体中文", lang: "zh-CN" }]} />
          </div>
          <div className={ROW}>
            <span className="font-medium">{t("Color mode")}</span>
            <div role="group" aria-label={t("Color mode")} className="inline-grid grid-cols-3 gap-1 rounded-lg bg-zinc-200/70 p-0.5 dark:bg-zinc-800">
              {THEMES.map(([mode, label, Icon]) => (
                <button key={mode} type="button" onClick={() => setTheme(mode)} aria-pressed={theme === mode}
                  className="flex min-h-7 items-center justify-center gap-1 rounded-md px-2 text-xs text-zinc-700 hover:text-zinc-950 aria-pressed:bg-white aria-pressed:font-medium aria-pressed:text-blue-700 aria-pressed:shadow-sm dark:text-zinc-300 dark:hover:text-white dark:aria-pressed:bg-zinc-700 dark:aria-pressed:text-blue-200">
                  <Icon className="size-3.5" aria-hidden />{t(label)}
                </button>
              ))}
            </div>
          </div>
        </section>
        <section className={CARD} aria-label={t("Application")}>
          <div className="px-3 py-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-baseline gap-x-2">
                <span className="font-medium">{t("Current version")}</span>
                <span className="text-xs text-zinc-600 tabular-nums dark:text-zinc-400">{version ? "v" + version : "—"}</span>
              </div>
              <button type="button" className={ACTION} onClick={() => void updater.checkForUpdates(true)} disabled={checking || downloading}>
                {checking ? <Loader2 className="size-3.5 animate-spin" aria-hidden /> : <ArrowDownCircle className="size-3.5" aria-hidden />}
                {t(checking ? "Checking..." : "Check for updates")}
              </button>
            </div>
            {status.state === "available" && (
              <div className="mt-2 rounded-md bg-blue-50 p-2.5 text-xs text-blue-900 dark:bg-blue-950 dark:text-blue-200">
                <p className="font-semibold">{t("FolderPainter v{version} is ready", { version: status.version ?? "" })}</p>
                {status.body && <p className="mt-1 max-h-20 overflow-y-auto whitespace-pre-wrap">{status.body}</p>}
                <div className="mt-2 flex flex-wrap gap-1.5">
                  <button type="button" onClick={() => void updater.downloadAndInstallUpdate()}
                    className="min-h-8 rounded-md bg-blue-700 px-2.5 font-semibold text-white hover:bg-blue-800">{t("Update & Restart")}</button>
                  <button type="button" onClick={updater.dismiss} className={ACTION}>{t("Later")}</button>
                </div>
              </div>
            )}
            {downloading && (
              <div className="mt-2 space-y-1 text-xs" role="status">
                <p>{t("Downloading update...")}</p>
                <progress className="block h-2 w-full accent-blue-600" aria-label={t("Downloading update...")}
                  max={status.total || 1} value={status.total ? status.downloaded : undefined} />
              </div>
            )}
            {status.state === "upToDate" && <p className="mt-2 text-xs text-emerald-700 dark:text-emerald-300" role="status">{t("FolderPainter is up to date.")}</p>}
            {status.state === "error" && <p className="mt-2 text-xs text-rose-700 dark:text-rose-300" role="alert" title={status.error}>{t("Update check failed.")}</p>}
          </div>
          <label className={ROW}>
            <span className="min-w-0">
              <span className="block font-medium">{t("Show in folder context menu")}</span>
              {menuError && <span className="mt-0.5 block text-xs text-rose-700 dark:text-rose-300" role="alert">{t("Could not access the folder context menu setting.")}</span>}
            </span>
            <input type="checkbox" className="size-4 shrink-0 accent-blue-600 disabled:opacity-50"
              aria-label={t("Show in folder context menu")} checked={menuVisible === true}
              disabled={typeof menuVisible !== "boolean" || savingMenu}
              onChange={(event) => void changeMenuVisibility(event.target.checked)} />
          </label>
          <div className="px-3 py-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-medium">{t("Windows icon cache")}</span>
              <button type="button" className={ACTION} onClick={repair} disabled={repairDisabled}
                title={t("Rebuild Windows icon cache and refresh shell")}>
                {repairing ? <Loader2 className="size-3.5 animate-spin" aria-hidden /> : <Wrench className="size-3.5" aria-hidden />}
                {t(repairing ? "Repairing..." : "Repair Icons")}
              </button>
            </div>
            {repairStatus && (
              <div className={"mt-2 text-xs " + (repairStatus.type === "error" ? "text-rose-700 dark:text-rose-300" : "text-emerald-700 dark:text-emerald-300")}>
                <p role={repairStatus.type === "error" ? "alert" : "status"}>{t(repairStatus.text)}</p>
                {repairStatus.detail && <details className="mt-1 break-all">
                  <summary className="cursor-pointer">{t("Error details")}</summary>
                  <p className="mt-1 select-text">{repairStatus.detail}</p>
                </details>}
              </div>
            )}
          </div>
        </section>
      </div>
    </dialog>
  );
}
