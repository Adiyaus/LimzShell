import type { InstalledApp, PinnedAppConfig, RunningApp } from "../../types/ipc.ts";
import { PREVIEW_MAX_WINDOWS } from "./dockLayoutMath.ts";

export interface DockDisplayItem {
  key: string;
  appKey: string;
  name: string;
  launchPath: string;
  args?: string;
  hwnd: number | null;
  iconBase64: string | null;
  isPinned: boolean;
  isRunning: boolean;
  isFocused: boolean;
  isMinimized: boolean;
  windowCount: number;
  windows: RunningApp[];
}

export function collectPreviewHwnds(item: DockDisplayItem): number[] {
  const seen = new Set<number>();
  const hwnds: number[] = [];
  for (const win of item.windows) {
    if (win.hwnd !== 0 && !seen.has(win.hwnd)) {
      seen.add(win.hwnd);
      hwnds.push(win.hwnd);
      if (hwnds.length >= PREVIEW_MAX_WINDOWS) {
        return hwnds;
      }
    }
  }
  if (hwnds.length === 0 && item.hwnd !== null && item.hwnd !== 0) {
    hwnds.push(item.hwnd);
  }
  return hwnds;
}

interface UwpPackageIdentity {
  pkgName: string;
  publisherId: string;
}

function extractUwpPackageIdentity(launchPath: string): UwpPackageIdentity | null {
  const lower = launchPath.trim().toLowerCase();
  if (!lower.startsWith("shell:appsfolder\\")) return null;
  const aumid = lower.slice("shell:appsfolder\\".length);
  const bangIdx = aumid.indexOf("!");
  if (bangIdx <= 0) return null;
  const family = aumid.slice(0, bangIdx);
  const underscoreIdx = family.lastIndexOf("_");
  if (underscoreIdx <= 0 || underscoreIdx === family.length - 1) return null;
  return {
    pkgName: family.slice(0, underscoreIdx),
    publisherId: family.slice(underscoreIdx + 1),
  };
}

function matchesUwpPackageExe(win: RunningApp, identity: UwpPackageIdentity): boolean {
  const exe = win.executablePath?.toLowerCase();
  if (!exe) return false;
  return (
    exe.includes(`\\windowsapps\\${identity.pkgName}_`) &&
    exe.includes(`__${identity.publisherId}\\`)
  );
}

export function buildDockItems(
  pinned: PinnedAppConfig[],
  running: RunningApp[],
): {
  pinnedItems: DockDisplayItem[];
  runningUnpinnedItems: DockDisplayItem[];
} {
  const runningByKey = new Map<string, RunningApp[]>();
  for (const win of running) {
    const k = win.appKey.toLowerCase();
    const bucket = runningByKey.get(k);
    if (bucket) {
      bucket.push(win);
    } else {
      runningByKey.set(k, [win]);
    }
  }

  const claimedHwnds = new Set<number>();

  const pinnedItems: DockDisplayItem[] = pinned.map((pin) => {
    let matches = runningByKey.get(pin.appKey.toLowerCase()) ?? [];
    if (matches.length === 0) {
      const uwpPkg = extractUwpPackageIdentity(pin.launchPath);
      if (uwpPkg) {
        matches = running.filter((win) => matchesUwpPackageExe(win, uwpPkg));
      }
    }
    for (const m of matches) {
      claimedHwnds.add(m.hwnd);
    }
    const primary =
      matches.find((m) => m.isFocused) ?? matches.find((m) => !m.isMinimized) ?? matches[0] ?? null;
    const orderedWindows = primary
      ? [primary, ...matches.filter((m) => m.hwnd !== primary.hwnd)]
      : [];

    return {
      key: `pin:${pin.id}`,
      appKey: pin.appKey,
      name: primary?.title ? `${pin.name} · ${primary.title}` : pin.name,
      launchPath: pin.launchPath.toLowerCase().startsWith("shell:appsfolder\\")
        ? pin.launchPath
        : (primary?.executablePath ?? pin.launchPath),
      args: pin.args,
      hwnd: primary ? primary.hwnd : null,
      iconBase64: primary?.iconBase64 ?? null,
      isPinned: true,
      isRunning: matches.length > 0,
      isFocused: matches.some((m) => m.isFocused),
      isMinimized: matches.length > 0 && matches.every((m) => m.isMinimized),
      windowCount: matches.length,
      windows: orderedWindows,
    };
  });

  const runningUnpinnedItems: DockDisplayItem[] = running
    .filter((win) => !claimedHwnds.has(win.hwnd))
    .map((win) => ({
      key: `win:${win.hwnd}`,
      appKey: win.appKey,
      name: win.title || win.processName,
      launchPath: win.executablePath ?? win.processName,
      hwnd: win.hwnd,
      iconBase64: win.iconBase64,
      isPinned: false,
      isRunning: true,
      isFocused: win.isFocused,
      isMinimized: win.isMinimized,
      windowCount: 1,
      windows: [win],
    }));

  return { pinnedItems, runningUnpinnedItems };
}

export function deriveAppKeyFromLaunchPath(launchPath: string, fallbackName = "app"): string {
  const trimmed = launchPath.trim();
  const lower = trimmed.toLowerCase();
  if (lower.startsWith("shell:appsfolder\\")) {
    const aumid = trimmed.slice("shell:appsfolder\\".length).trim();
    const bangIdx = aumid.indexOf("!");
    if (bangIdx > 0) {
      const pkg = aumid.slice(0, bangIdx);
      const appId = aumid.slice(bangIdx + 1).trim();
      if (
        appId &&
        appId.toLowerCase() !== "app" &&
        appId.toLowerCase() !== "application" &&
        !appId.includes(".")
      ) {
        return appId.toLowerCase().replace(/\.exe$/i, "");
      }
      const pkgBase = pkg.split("_")[0] ?? pkg;
      const pkgTail = pkgBase.split(".").pop() ?? pkgBase;
      if (pkgTail) return pkgTail.toLowerCase();
    }
    return (aumid || fallbackName).toLowerCase();
  }
  const base = trimmed.split(/[\\/]/).pop() ?? trimmed;
  const stripped = base.toLowerCase().replace(/\.exe$/i, "");
  return stripped || fallbackName.toLowerCase().replace(/\s+/g, "-");
}

export function derivePinFromInstalledApp(app: InstalledApp): PinnedAppConfig {
  const appKey = deriveAppKeyFromLaunchPath(app.launchPath, app.name);
  return {
    id: `pin-${appKey}`,
    appKey,
    name: app.name.trim() || appKey,
    launchPath: app.launchPath,
    ...(app.args ? { args: app.args } : {}),
  };
}

function sameLaunchTarget(
  a: Pick<PinnedAppConfig, "launchPath" | "args">,
  b: Pick<PinnedAppConfig, "launchPath" | "args">,
): boolean {
  return (
    a.launchPath.trim().toLowerCase() === b.launchPath.trim().toLowerCase() &&
    (a.args ?? "").trim().toLowerCase() === (b.args ?? "").trim().toLowerCase()
  );
}

export function isInstalledAppPinned(
  pinned: readonly PinnedAppConfig[],
  app: InstalledApp,
): boolean {
  const candidate = derivePinFromInstalledApp(app);
  const targetKey = candidate.appKey.toLowerCase();
  return pinned.some((p) => p.appKey.toLowerCase() === targetKey || sameLaunchTarget(p, candidate));
}

export function toggleInstalledAppPin(
  pinned: PinnedAppConfig[],
  app: InstalledApp,
): PinnedAppConfig[] {
  const candidate = derivePinFromInstalledApp(app);
  const targetKey = candidate.appKey.toLowerCase();
  const exists = pinned.some(
    (p) => p.appKey.toLowerCase() === targetKey || sameLaunchTarget(p, candidate),
  );
  if (exists) {
    return pinned.filter(
      (p) => p.appKey.toLowerCase() !== targetKey && !sameLaunchTarget(p, candidate),
    );
  }
  return [...pinned, candidate];
}

export function togglePinnedApp(
  pinned: PinnedAppConfig[],
  candidate: PinnedAppConfig,
): PinnedAppConfig[] {
  const targetKey = candidate.appKey.toLowerCase();
  const exists = pinned.some((p) => p.appKey.toLowerCase() === targetKey);
  if (exists) {
    return pinned.filter((p) => p.appKey.toLowerCase() !== targetKey);
  }
  return [...pinned, candidate];
}

export function reorderPinnedApps<T>(list: readonly T[], fromIndex: number, toIndex: number): T[] {
  if (
    !Number.isInteger(fromIndex) ||
    !Number.isInteger(toIndex) ||
    fromIndex < 0 ||
    toIndex < 0 ||
    fromIndex >= list.length ||
    toIndex >= list.length ||
    fromIndex === toIndex
  ) {
    return [...list];
  }
  const next = [...list];
  const [moved] = next.splice(fromIndex, 1);
  next.splice(toIndex, 0, moved);
  return next;
}

export function getPinnedAppIndex(list: readonly PinnedAppConfig[], targetKeyOrId: string): number {
  const needle = targetKeyOrId.trim().toLowerCase();
  if (!needle) return -1;
  return list.findIndex((p) => p.appKey.toLowerCase() === needle || p.id.toLowerCase() === needle);
}

export function movePinnedAppLeft(
  list: readonly PinnedAppConfig[],
  targetKeyOrId: string,
): PinnedAppConfig[] {
  const idx = getPinnedAppIndex(list, targetKeyOrId);
  if (idx <= 0) return [...list];
  return reorderPinnedApps(list, idx, idx - 1);
}

export function movePinnedAppRight(
  list: readonly PinnedAppConfig[],
  targetKeyOrId: string,
): PinnedAppConfig[] {
  const idx = getPinnedAppIndex(list, targetKeyOrId);
  if (idx < 0 || idx >= list.length - 1) return [...list];
  return reorderPinnedApps(list, idx, idx + 1);
}

export function computeDragTargetIndex(
  slotCenters: readonly number[],
  fromIndex: number,
  dragCenterX: number,
): number {
  if (slotCenters.length <= 1 || fromIndex < 0 || fromIndex >= slotCenters.length) {
    return Math.max(0, fromIndex);
  }
  let bestIdx = fromIndex;
  let bestDist = Number.POSITIVE_INFINITY;
  for (let i = 0; i < slotCenters.length; i += 1) {
    const dist = Math.abs(dragCenterX - slotCenters[i]);
    if (dist < bestDist) {
      bestDist = dist;
      bestIdx = i;
    }
  }
  return bestIdx;
}

export function mergeSyncedWindowsPins(
  existing: PinnedAppConfig[],
  windowsPins: PinnedAppConfig[],
  replaceDefaults: boolean,
): PinnedAppConfig[] {
  if (windowsPins.length === 0) {
    return existing;
  }
  if (replaceDefaults) {
    return windowsPins;
  }

  const seenKeys = new Set(existing.map((p) => p.appKey.toLowerCase()));
  const seenPaths = new Set(existing.map((p) => p.launchPath.toLowerCase()));
  const merged = [...existing];

  for (const pin of windowsPins) {
    const k = pin.appKey.toLowerCase();
    const lp = pin.launchPath.toLowerCase();
    if (!seenKeys.has(k) && !seenPaths.has(lp)) {
      seenKeys.add(k);
      seenPaths.add(lp);
      merged.push(pin);
    }
  }
  return merged;
}
