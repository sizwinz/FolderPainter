(() => {
  const THEME_STORAGE_KEY = "folderpainter_theme";
  let raw = null;
  try {
    raw = window.localStorage.getItem(THEME_STORAGE_KEY);
  } catch {
    raw = null;
  }

  const normalized = typeof raw === "string" ? raw.trim().toLowerCase() : "";
  const preference =
    normalized === "dark" || normalized === "light" || normalized === "system"
      ? normalized
      : "light";

  let systemDark = false;
  try {
    systemDark =
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches;
  } catch {
    systemDark = false;
  }

  const resolved = preference === "system" ? (systemDark ? "dark" : "light") : preference;
  const root = document.documentElement;
  root.classList.toggle("dark", resolved === "dark");
  root.dataset.theme = resolved;
  root.style.colorScheme = resolved;

  const meta = document.querySelector('meta[name="color-scheme"]');
  if (meta) {
    meta.setAttribute("content", resolved);
  }
})();
