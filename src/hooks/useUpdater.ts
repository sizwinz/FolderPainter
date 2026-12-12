import { useState } from "react";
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

export function formatUpdaterError(err: unknown): string {
  const raw = err instanceof Error ? err.message : String(err || "Unknown update error");
  const lower = raw.toLowerCase();
  if (lower.includes("signature") || lower.includes("minisign") || lower.includes("verify")) {
    return "Update signature verification failed. The download was rejected to protect your system.";
  }
  if (
    lower.includes("network") ||
    lower.includes("connect") ||
    lower.includes("timed out") ||
    lower.includes("dns") ||
    lower.includes("reqwest") ||
    lower.includes("http")
  ) {
    return "Unable to reach GitHub Releases. Check your connection and retry when online.";
  }
  if (lower.includes("permission") || lower.includes("access is denied") || lower.includes("ebusy")) {
    return "Update installation failed due to file lock or permissions. Close other FolderPainter processes and retry.";
  }
  return raw;
}

export function useUpdater() {
  const [status, setStatus] = useState<UpdateStatus>({ state: "idle" });

  const checkForUpdates = async (interactive: boolean = true) => {
    try {
      setStatus({ state: "checking" });
      const update = await check();

      if (update?.available) {
        setStatus({
          state: "available",
          version: update.version,
          body: update.body,
        });
      } else {
        if (interactive) {
          setStatus({ state: "upToDate" });
          setTimeout(() => setStatus({ state: "idle" }), 4000);
        } else {
          setStatus({ state: "idle" });
        }
      }
    } catch (err) {
      console.warn("Update check failed:", err);
      if (interactive) {
        setStatus({
          state: "error",
          error: formatUpdaterError(err),
        });
      } else {
        setStatus({ state: "idle" });
      }
    }
  };

  const downloadAndInstallUpdate = async () => {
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
      setStatus({
        state: "error",
        error: formatUpdaterError(err),
      });
    }
  };

  const dismiss = () => {
    setStatus({ state: "idle" });
  };

  return {
    status,
    checkForUpdates,
    downloadAndInstallUpdate,
    dismiss,
  };
}
