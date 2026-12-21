import type { AppUpdateProgressEvent } from "../../types/ipc.ts";

export function clampUpdatePercent(
  percent: number | null | undefined,
): number | null {
  if (typeof percent !== "number" || !Number.isFinite(percent)) {
    return null;
  }
  return Math.max(0, Math.min(100, Math.round(percent)));
}

export function formatVersionTag(
  version: string | null | undefined,
  fallback = "0.0.0",
): string {
  const raw = (version ?? "").trim().replace(/^v/i, "");
  const normalized = raw.length > 0 ? raw : fallback.trim().replace(/^v/i, "");
  return `v${normalized || "0.0.0"}`;
}

export function formatReleaseDate(
  iso: string | null | undefined,
): string | null {
  if (!iso || !iso.trim()) return null;
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return null;
  return new Intl.DateTimeFormat("en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
    timeZone: "UTC",
  }).format(parsed);
}

export function summarizeReleaseNotes(
  notes: string | null | undefined,
  maxChars = 160,
): string | null {
  if (!notes) return null;
  const collapsed = notes.replace(/\s+/g, " ").trim();
  if (!collapsed) return null;
  const limit = Math.max(16, Math.floor(maxChars));
  if (collapsed.length <= limit) return collapsed;
  return `${collapsed.slice(0, limit - 3).trimEnd()}...`;
}

export function describeUpdateProgress(
  progress: AppUpdateProgressEvent | null,
): string {
  if (!progress) return "Preparing update...";
  switch (progress.stage) {
    case "downloading": {
      const pct = clampUpdatePercent(progress.percent);
      return pct !== null
        ? `Downloading update... ${pct}%`
        : "Downloading update...";
    }
    case "verifying":
      return "Verifying signature...";
    case "installing":
      return "Installing update and restarting...";
    case "error":
      return progress.message?.trim() || "Update failed";
  }
}
