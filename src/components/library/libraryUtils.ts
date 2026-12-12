import type { LegacyDiscoveryReport } from "../../lib/types";

export type SmartFilter =
  | "all"
  | "favorites"
  | "recent"
  | "pinned"
  | "imported"
  | "studio"
  | "collection";

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function formatShortDate(unixSecs?: number | null): string {
  if (!unixSecs) return "Never";
  return new Date(unixSecs * 1000).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
}

export function friendlySourceLabel(sourceType: string): string {
  switch (sourceType) {
    case "imported_ico":
      return "ICO";
    case "imported_image":
      return "Image";
    case "generated_preset":
      return "Preset";
    case "generated_color":
      return "Color";
    case "designed":
      return "Studio";
    case "pack":
      return "Icon Pack";
    case "online":
      return "Online";
    case "legacy_generated":
      return "Legacy Color";
    case "legacy_imported":
      return "Legacy Import";
    case "legacy_designed":
      return "Legacy Studio";
    case "legacy_cached":
      return "Legacy Cached";
    default:
      return sourceType;
  }
}

export function isAutoColorLegacyItem(item: LegacyDiscoveryReport["items"][number]): boolean {
  return (
    item.source_bucket === "data_icons" ||
    item.source_bucket === "legacy_icons" ||
    item.source_type === "legacy_generated"
  );
}
