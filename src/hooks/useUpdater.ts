import { useEffect, useRef, useState } from "react";
import { check } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

export interface UpdateStatus {
  state: "idle" | "checking" | "available" | "downloading" | "upToDate" | "error";
  version?: string;
  body?: string;
  downloaded?: number;
  total?: number;
  error?: string;
}

export function useUpdater() {
  const [status, setStatus] = useState<UpdateStatus>({ state: "idle" });
  const busy = useRef(false);
  const checked = useRef(false);
  const feedbackTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(feedbackTimer.current), []);

  const feedback = (state: UpdateStatus, duration: number) => {
    setStatus(state);
    feedbackTimer.current = setTimeout(() => setStatus({ state: "idle" }), duration);
  };

  const checkForUpdates = async (interactive: boolean = true) => {
    if (busy.current || (!interactive && checked.current)) return;
    busy.current = checked.current = true;
    clearTimeout(feedbackTimer.current);
    try {
      setStatus({ state: "checking" });
      const update = await check();

      if (update?.available) {
        await update.close().catch(() => {});
        setStatus({
          state: "available",
          version: update.version,
          body: update.body,
        });
      } else {
        if (interactive) {
          feedback({ state: "upToDate" }, 4000);
        } else {
          setStatus({ state: "idle" });
        }
      }
    } catch (err) {
      console.warn("Update check failed:", err);
      if (interactive) {
        feedback({
          state: "error",
          error: err instanceof Error ? err.message : String(err),
        }, 5000);
      } else {
        setStatus({ state: "idle" });
      }
    } finally { busy.current = false; }
  };

  const downloadAndInstallUpdate = async () => {
    if (busy.current) return;
    busy.current = true;
    clearTimeout(feedbackTimer.current);
    try {
      setStatus((prev) => ({ ...prev, state: "downloading", downloaded: 0, total: 0 }));
      const update = await check();
      if (!update?.available) {
        setStatus({ state: "idle" });
        return;
      }

      let totalBytes = 0;
      let downloadedBytes = 0;

      await update.downloadAndInstall((event) => {
        switch (event.event) {
          case "Started":
            totalBytes = event.data.contentLength ?? 0;
            setStatus((prev) => ({ ...prev, total: totalBytes }));
            break;
          case "Progress":
            downloadedBytes += event.data.chunkLength;
            setStatus((prev) => ({ ...prev, downloaded: downloadedBytes, total: totalBytes }));
            break;
          case "Finished":
            break;
        }
      });

      await relaunch();
    } catch (err) {
      feedback({
        state: "error",
        error: err instanceof Error ? err.message : String(err),
      }, 5000);
    } finally { busy.current = false; }
  };

  const dismiss = () => {
    clearTimeout(feedbackTimer.current);
    setStatus({ state: "idle" });
  };

  return {
    status,
    checkForUpdates,
    downloadAndInstallUpdate,
    dismiss,
  };
}
