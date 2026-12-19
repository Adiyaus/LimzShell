import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useShellStore } from "@/stores/useShellStore";
import { recordDiagnosticError } from "@/lib/diagnostics";
import {
  SHELL_EVENTS,
  type InstalledApp,
  type SwitcherOpenEvent,
  type SwitcherStepEvent,
} from "@/types/ipc";
import {
  resolveOverlayBlurCommand,
  resolveOverlayEventTransition,
  type CenterOverlayMode,
} from "../centerOverlayState";
import { useSwitcherOverlay } from "./useSwitcherOverlay";

export type { CenterOverlayMode };

const SEARCH_BLUR_GRACE_MS = 200;
const SWITCHER_BLUR_GRACE_MS = 250;

interface UseCenterOverlayParams {
  isFullscreenHidden: boolean;
  onBeforeOverlayOpen: () => void;
  onCloseAllIslands: () => void;
}

export function useCenterOverlay({
  isFullscreenHidden,
  onBeforeOverlayOpen,
  onCloseAllIslands,
}: UseCenterOverlayParams) {
  const setAutoHidden = useShellStore((s) => s.setAutoHidden);

  const [centerOverlayMode, setCenterOverlayMode] = useState<CenterOverlayMode>(null);
  const [installedApps, setInstalledApps] = useState<InstalledApp[]>([]);
  const [loadingApps, setLoadingApps] = useState(false);
  const [refreshingApps, setRefreshingApps] = useState(false);
  const [searchOpenSeq, setSearchOpenSeq] = useState(0);

  const isFullscreenHiddenRef = useRef(isFullscreenHidden);
  isFullscreenHiddenRef.current = isFullscreenHidden;
  const centerOverlayModeRef = useRef<CenterOverlayMode>(centerOverlayMode);
  centerOverlayModeRef.current = centerOverlayMode;
  const installedAppsCountRef = useRef(0);
  installedAppsCountRef.current = installedApps.length;
  const searchOpenedAtRef = useRef<number>(0);

  const onBeforeOverlayOpenRef = useRef(onBeforeOverlayOpen);
  onBeforeOverlayOpenRef.current = onBeforeOverlayOpen;
  const onCloseAllIslandsRef = useRef(onCloseAllIslands);
  onCloseAllIslandsRef.current = onCloseAllIslands;

  const resetSwitcherRef = useRef<() => void>(() => {});
  const closeCenterOverlay = useCallback((notifyBackend: boolean) => {
    const current = centerOverlayModeRef.current;
    if (current === null) return;
    centerOverlayModeRef.current = null;
    setCenterOverlayMode(null);

    if (current === "search") {
      if (notifyBackend) {
        void invoke("hide_search_panel").catch((err) =>
          recordDiagnosticError("search.hide", err),
        );
      }
      return;
    }

    resetSwitcherRef.current();
    if (notifyBackend) {
      void invoke("hide_window_switcher").catch((err) =>
        recordDiagnosticError("switcher.hide", err),
      );
    }
  }, []);

  const clearOverlayModeOnly = useCallback(() => {
    centerOverlayModeRef.current = null;
    setCenterOverlayMode(null);
  }, []);

  const closeSwitcherOverlay = useCallback(() => {
    closeCenterOverlay(true);
  }, [closeCenterOverlay]);

  const switcher = useSwitcherOverlay({
    isSwitcherActive: centerOverlayMode === "switcher",
    onCloseSwitcherOverlay: closeSwitcherOverlay,
    onClearOverlayMode: clearOverlayModeOnly,
  });
  resetSwitcherRef.current = switcher.resetSwitcherUiState;
  // Keep latest switcher callbacks/refs out of effect deps so Tauri listeners never tear down mid-session.
  const switcherRef = useRef(switcher);
  switcherRef.current = switcher;

  const loadInstalledApps = useCallback((forceRefresh = false) => {
    if (forceRefresh) {
      setRefreshingApps(true);
    } else if (installedAppsCountRef.current === 0) {
      setLoadingApps(true);
    }
    void invoke<InstalledApp[]>("get_installed_apps", { forceRefresh })
      .then((list) => setInstalledApps(list))
      .catch((err) => recordDiagnosticError("search.get_installed_apps", err))
      .finally(() => {
        setLoadingApps(false);
        setRefreshingApps(false);
      });
  }, []);

  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    const register = <T,>(eventName: string, handler: (payload: T) => void) => {
      void listen<T>(eventName, (event) => {
        if (active) handler(event.payload);
      })
        .then((unlisten) => {
          if (active) unlisteners.push(unlisten);
          else unlisten();
        })
        .catch((err) =>
          recordDiagnosticError(`overlay.listen.${eventName}`, err),
        );
    };

    register<InstalledApp[]>(SHELL_EVENTS.INSTALLED_APPS_UPDATED, (list) => {
      if (Array.isArray(list)) {
        setInstalledApps(list);
      }
    });

    register<void>(SHELL_EVENTS.SEARCH_OPEN, () => {
      const transition = resolveOverlayEventTransition(
        centerOverlayModeRef.current,
        isFullscreenHiddenRef.current,
        "search-open",
      );
      if (!transition.accepted) return;
      if (transition.shouldResetAutoHidden) {
        setAutoHidden(false);
      }
      onBeforeOverlayOpenRef.current();
      if (transition.shouldResetSwitcher) {
        switcherRef.current.resetSwitcherUiState();
      }
      searchOpenedAtRef.current = Date.now();
      centerOverlayModeRef.current = transition.nextMode;
      setCenterOverlayMode(transition.nextMode);
      setSearchOpenSeq((seq) => seq + 1);
      // Always ping backend so cached list returns immediately and stale TTL triggers background refresh.
      loadInstalledApps(false);
    });

    register<void>(SHELL_EVENTS.SEARCH_CLOSE, () => {
      const transition = resolveOverlayEventTransition(
        centerOverlayModeRef.current,
        isFullscreenHiddenRef.current,
        "search-close",
      );
      if (!transition.accepted) return;
      centerOverlayModeRef.current = transition.nextMode;
      setCenterOverlayMode(transition.nextMode);
    });

    register<SwitcherOpenEvent>(SHELL_EVENTS.SWITCHER_OPEN, (payload) => {
      const transition = resolveOverlayEventTransition(
        centerOverlayModeRef.current,
        isFullscreenHiddenRef.current,
        "switcher-open",
      );
      if (!transition.accepted) return;
      if (transition.shouldResetAutoHidden) {
        setAutoHidden(false);
      }
      onBeforeOverlayOpenRef.current();
      switcherRef.current.openSwitcherSession(
        payload?.windows ?? [],
        payload?.initialIndex ?? 0,
      );
      centerOverlayModeRef.current = transition.nextMode;
      setCenterOverlayMode(transition.nextMode);
    });

    register<SwitcherStepEvent>(SHELL_EVENTS.SWITCHER_STEP, (payload) => {
      if (centerOverlayModeRef.current !== "switcher") return;
      switcherRef.current.stepSwitcherSession(Boolean(payload?.reverse));
    });

    const handleSwitcherCloseEvent = (eventType: "switcher-commit" | "switcher-cancel") => {
      const transition = resolveOverlayEventTransition(
        centerOverlayModeRef.current,
        isFullscreenHiddenRef.current,
        eventType,
      );
      if (!transition.accepted) return;
      centerOverlayModeRef.current = transition.nextMode;
      setCenterOverlayMode(transition.nextMode);
      if (transition.shouldResetSwitcher) {
        switcherRef.current.resetSwitcherUiState();
      }
    };

    register<void>(SHELL_EVENTS.SWITCHER_COMMIT, () =>
      handleSwitcherCloseEvent("switcher-commit"),
    );
    register<void>(SHELL_EVENTS.SWITCHER_CANCEL, () =>
      handleSwitcherCloseEvent("switcher-cancel"),
    );

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [loadInstalledApps, setAutoHidden]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (centerOverlayModeRef.current === "switcher") {
        switcherRef.current.handleSwitcherKeyDown(e);
        return;
      }
      if (e.key === "Escape" && !e.defaultPrevented) {
        onCloseAllIslandsRef.current();
      }
    };

    const onWindowFocus = () => {
      if (centerOverlayModeRef.current === "search") {
        searchOpenedAtRef.current = Date.now();
      }
    };

    const onWindowBlur = () => {
      const command = resolveOverlayBlurCommand({
        mode: centerOverlayModeRef.current,
        nowMs: Date.now(),
        searchOpenedAtMs: searchOpenedAtRef.current,
        switcherOpenedAtMs: switcherRef.current.switcherOpenedAtRef.current,
        searchGraceMs: SEARCH_BLUR_GRACE_MS,
        switcherGraceMs: SWITCHER_BLUR_GRACE_MS,
      });
      if (command === "hide-search") {
        void invoke("hide_search_panel", { fromBlur: true }).catch((err) =>
          recordDiagnosticError("search.hide_blur", err),
        );
      } else if (command === "hide-switcher") {
        void invoke("hide_window_switcher", { fromBlur: true }).catch((err) =>
          recordDiagnosticError("switcher.hide_blur", err),
        );
      } else if (command === "close-all") {
        onCloseAllIslandsRef.current();
      }
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("focus", onWindowFocus);
    window.addEventListener("blur", onWindowBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("focus", onWindowFocus);
      window.removeEventListener("blur", onWindowBlur);
    };
  }, []);

  return {
    centerOverlayMode,
    installedApps,
    loadingApps,
    refreshingApps,
    searchOpenSeq,
    loadInstalledApps,
    closeCenterOverlay,
    filteredSwitcherWindows: switcher.filteredSwitcherWindows,
    switcherSelectedIndex: switcher.switcherSelectedIndex,
    switcherFilterQuery: switcher.switcherFilterQuery,
    switcherStickyMode: switcher.switcherStickyMode,
    switcherPreviewsByHwnd: switcher.switcherPreviewsByHwnd,
    switcherLoadingPreviews: switcher.switcherLoadingPreviews,
    commitSwitcherWindow: switcher.commitSwitcherWindow,
    clearSwitcherPreviews: switcher.clearSwitcherPreviews,
    handleSelectSwitcherIndex: switcher.handleSelectSwitcherIndex,
    handleCloseSwitcherWindowItem: switcher.handleCloseSwitcherWindowItem,
    handleClearSwitcherFilter: switcher.handleClearSwitcherFilter,
    handleToggleSwitcherSticky: switcher.handleToggleSwitcherSticky,
  };
}
