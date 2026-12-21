import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { RunningApp, WindowPreview } from "@/types/ipc";
import { recordDiagnosticError } from "@/lib/diagnostics";
import { clampSwitcherIndex } from "../centerOverlayState";
import { filterSwitcherWindows, stepSelectionIndex } from "../switcherHelpers";

const SWITCHER_PREVIEW_CHUNK_SIZE = 8;

interface UseSwitcherOverlayParams {
  isSwitcherActive: boolean;
  onCloseSwitcherOverlay: () => void;
  onClearOverlayMode: () => void;
}

export function useSwitcherOverlay({
  isSwitcherActive,
  onCloseSwitcherOverlay,
  onClearOverlayMode,
}: UseSwitcherOverlayParams) {
  const [switcherWindows, setSwitcherWindows] = useState<RunningApp[]>([]);
  const [switcherSelectedIndex, setSwitcherSelectedIndex] = useState(0);
  const [switcherFilterQuery, setSwitcherFilterQuery] = useState("");
  const [switcherStickyMode, setSwitcherStickyMode] = useState(false);
  const [switcherPreviewsByHwnd, setSwitcherPreviewsByHwnd] = useState<
    Record<number, WindowPreview>
  >({});
  const [switcherLoadingPreviews, setSwitcherLoadingPreviews] = useState(false);

  const switcherWindowsRef = useRef<RunningApp[]>([]);
  switcherWindowsRef.current = switcherWindows;
  const switcherFilterRef = useRef("");
  switcherFilterRef.current = switcherFilterQuery;
  const switcherSelectedIdxRef = useRef(0);
  switcherSelectedIdxRef.current = switcherSelectedIndex;
  const switcherStickyRef = useRef(false);
  switcherStickyRef.current = switcherStickyMode;
  const switcherOpenedAtRef = useRef<number>(0);
  const switcherPreviewSeqRef = useRef(0);

  const onCloseSwitcherRef = useRef(onCloseSwitcherOverlay);
  onCloseSwitcherRef.current = onCloseSwitcherOverlay;
  const onClearOverlayModeRef = useRef(onClearOverlayMode);
  onClearOverlayModeRef.current = onClearOverlayMode;

  const filteredSwitcherWindows = useMemo(
    () => filterSwitcherWindows(switcherWindows, switcherFilterQuery),
    [switcherWindows, switcherFilterQuery],
  );

  const resetSwitcherUiState = useCallback(() => {
    switcherPreviewSeqRef.current += 1;
    switcherWindowsRef.current = [];
    switcherFilterRef.current = "";
    switcherStickyRef.current = false;
    switcherSelectedIdxRef.current = 0;
    setSwitcherWindows((prev) => (prev.length === 0 ? prev : []));
    setSwitcherFilterQuery("");
    setSwitcherStickyMode(false);
    setSwitcherSelectedIndex(0);
    setSwitcherPreviewsByHwnd((prev) => (Object.keys(prev).length === 0 ? prev : {}));
    setSwitcherLoadingPreviews(false);
  }, []);

  const syncSwitcherSelectionToBackend = useCallback(
    (hwnd: number | undefined, filtered: boolean) => {
      void invoke("sync_switcher_selection", {
        hwnd: hwnd ?? null,
        customFiltered: filtered,
      }).catch((err) => recordDiagnosticError("switcher.sync_selection", err));
    },
    [],
  );

  const fetchSwitcherPreviews = useCallback((list: RunningApp[]) => {
    const seq = ++switcherPreviewSeqRef.current;
    const hwnds = list.map((w) => w.hwnd).filter((h) => h !== 0);
    if (hwnds.length === 0) {
      setSwitcherLoadingPreviews(false);
      return;
    }

    setSwitcherLoadingPreviews(true);
    const chunks: number[][] = [];
    for (let i = 0; i < hwnds.length; i += SWITCHER_PREVIEW_CHUNK_SIZE) {
      chunks.push(hwnds.slice(i, i + SWITCHER_PREVIEW_CHUNK_SIZE));
    }

    void Promise.allSettled(
      chunks.map((chunk) =>
        invoke<WindowPreview[]>("get_app_window_previews", { hwnds: chunk }).then(
          (batch) => {
            if (switcherPreviewSeqRef.current !== seq) return;
            if (!Array.isArray(batch) || batch.length === 0) return;
            setSwitcherPreviewsByHwnd((prev) => {
              const next = { ...prev };
              for (const p of batch) {
                next[p.hwnd] = p;
              }
              return next;
            });
          },
        ),
      ),
    ).finally(() => {
      if (switcherPreviewSeqRef.current === seq) {
        setSwitcherLoadingPreviews(false);
      }
    });
  }, []);

  const openSwitcherSession = useCallback(
    (windows: RunningApp[], initialIndex: number) => {
      switcherOpenedAtRef.current = Date.now();
      const list = Array.isArray(windows) ? windows : [];
      const safeIndex = clampSwitcherIndex(initialIndex, list.length);
      switcherWindowsRef.current = list;
      switcherFilterRef.current = "";
      switcherStickyRef.current = false;
      switcherSelectedIdxRef.current = safeIndex;

      setSwitcherWindows(list);
      setSwitcherFilterQuery("");
      setSwitcherStickyMode(false);
      setSwitcherSelectedIndex(safeIndex);
      setSwitcherPreviewsByHwnd((prev) => (Object.keys(prev).length === 0 ? prev : {}));
      fetchSwitcherPreviews(list);
    },
    [fetchSwitcherPreviews],
  );

  const stepSwitcherSession = useCallback(
    (reverse: boolean) => {
      const isFiltered = switcherFilterRef.current.trim().length > 0;
      const filtered = filterSwitcherWindows(
        switcherWindowsRef.current,
        switcherFilterRef.current,
      );
      const nextIdx = stepSelectionIndex(
        switcherSelectedIdxRef.current,
        filtered.length,
        reverse,
      );
      switcherSelectedIdxRef.current = nextIdx;
      setSwitcherSelectedIndex(nextIdx);
      if (isFiltered) {
        syncSwitcherSelectionToBackend(filtered[nextIdx]?.hwnd, true);
      }
    },
    [syncSwitcherSelectionToBackend],
  );

  const commitSwitcherWindow = useCallback(
    (hwnd: number | undefined) => {
      if (!hwnd) {
        onCloseSwitcherRef.current();
        return;
      }
      onClearOverlayModeRef.current();
      resetSwitcherUiState();
      void invoke("commit_switcher_window", { hwnd }).catch((err) =>
        recordDiagnosticError("switcher.commit_window", err),
      );
    },
    [resetSwitcherUiState],
  );

  useEffect(() => {
    if (!isSwitcherActive) {
      resetSwitcherUiState();
      return;
    }
    if (
      switcherSelectedIndex >= filteredSwitcherWindows.length &&
      filteredSwitcherWindows.length > 0
    ) {
      switcherSelectedIdxRef.current = 0;
      setSwitcherSelectedIndex(0);
    }
  }, [
    isSwitcherActive,
    filteredSwitcherWindows.length,
    resetSwitcherUiState,
    switcherSelectedIndex,
  ]);

  const handleSwitcherKeyDown = useCallback(
    (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onCloseSwitcherRef.current();
        return;
      }

      if (e.key === "Enter") {
        e.preventDefault();
        const filtered = filterSwitcherWindows(
          switcherWindowsRef.current,
          switcherFilterRef.current,
        );
        const target = filtered[switcherSelectedIdxRef.current] ?? filtered[0];
        commitSwitcherWindow(target?.hwnd);
        return;
      }

      if (e.key === "ArrowRight" || e.key === "ArrowDown" || e.key === "Tab") {
        e.preventDefault();
        const isFiltered = switcherFilterRef.current.trim().length > 0;
        const filtered = filterSwitcherWindows(
          switcherWindowsRef.current,
          switcherFilterRef.current,
        );
        const nextIdx = stepSelectionIndex(
          switcherSelectedIdxRef.current,
          filtered.length,
          e.shiftKey && e.key === "Tab",
        );
        switcherSelectedIdxRef.current = nextIdx;
        setSwitcherSelectedIndex(nextIdx);
        syncSwitcherSelectionToBackend(filtered[nextIdx]?.hwnd, isFiltered);
        return;
      }

      if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
        e.preventDefault();
        const isFiltered = switcherFilterRef.current.trim().length > 0;
        const filtered = filterSwitcherWindows(
          switcherWindowsRef.current,
          switcherFilterRef.current,
        );
        const nextIdx = stepSelectionIndex(
          switcherSelectedIdxRef.current,
          filtered.length,
          true,
        );
        switcherSelectedIdxRef.current = nextIdx;
        setSwitcherSelectedIndex(nextIdx);
        syncSwitcherSelectionToBackend(filtered[nextIdx]?.hwnd, isFiltered);
        return;
      }

      if (e.key === "Backspace") {
        e.preventDefault();
        const nextQuery = e.ctrlKey ? "" : switcherFilterRef.current.slice(0, -1);
        const nextFiltered = filterSwitcherWindows(
          switcherWindowsRef.current,
          nextQuery,
        );
        switcherFilterRef.current = nextQuery;
        switcherSelectedIdxRef.current = 0;
        setSwitcherFilterQuery(nextQuery);
        setSwitcherSelectedIndex(0);
        syncSwitcherSelectionToBackend(
          nextFiltered[0]?.hwnd,
          nextQuery.trim().length > 0,
        );
        return;
      }

      if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        const nextQuery = switcherFilterRef.current + e.key;
        const nextFiltered = filterSwitcherWindows(
          switcherWindowsRef.current,
          nextQuery,
        );
        switcherFilterRef.current = nextQuery;
        switcherSelectedIdxRef.current = 0;
        setSwitcherFilterQuery(nextQuery);
        setSwitcherSelectedIndex(0);
        if (!switcherStickyRef.current) {
          switcherStickyRef.current = true;
          setSwitcherStickyMode(true);
          void invoke("set_switcher_sticky_mode", { sticky: true }).catch((err) =>
            recordDiagnosticError("switcher.set_sticky", err),
          );
        }
        syncSwitcherSelectionToBackend(
          nextFiltered[0]?.hwnd,
          nextQuery.trim().length > 0,
        );
      }
    },
    [commitSwitcherWindow, syncSwitcherSelectionToBackend],
  );

  const clearSwitcherPreviews = useCallback(() => {
    switcherPreviewSeqRef.current += 1;
    setSwitcherPreviewsByHwnd((prev) => (Object.keys(prev).length === 0 ? prev : {}));
  }, []);

  const handleSelectSwitcherIndex = useCallback(
    (idx: number, hwnd: number) => {
      switcherSelectedIdxRef.current = idx;
      setSwitcherSelectedIndex(idx);
      syncSwitcherSelectionToBackend(hwnd, switcherFilterRef.current.trim().length > 0);
    },
    [syncSwitcherSelectionToBackend],
  );

  const handleCloseSwitcherWindowItem = useCallback(
    (hwnd: number) => {
      void invoke("close_window", { hwnd }).catch((err) =>
        recordDiagnosticError("switcher.close_window", err),
      );
      setSwitcherWindows((prev) => {
        const next = prev.filter((w) => w.hwnd !== hwnd);
        switcherWindowsRef.current = next;
        const nextFiltered = filterSwitcherWindows(next, switcherFilterRef.current);
        const nextIdx =
          nextFiltered.length > 0
            ? Math.min(switcherSelectedIdxRef.current, nextFiltered.length - 1)
            : 0;
        switcherSelectedIdxRef.current = nextIdx;
        setSwitcherSelectedIndex(nextIdx);
        syncSwitcherSelectionToBackend(
          nextFiltered[nextIdx]?.hwnd,
          switcherFilterRef.current.trim().length > 0,
        );
        if (next.length === 0) {
          onCloseSwitcherRef.current();
        }
        return next;
      });
    },
    [syncSwitcherSelectionToBackend],
  );

  const handleClearSwitcherFilter = useCallback(() => {
    switcherFilterRef.current = "";
    switcherSelectedIdxRef.current = 0;
    setSwitcherFilterQuery("");
    setSwitcherSelectedIndex(0);
    syncSwitcherSelectionToBackend(switcherWindowsRef.current[0]?.hwnd, false);
  }, [syncSwitcherSelectionToBackend]);

  const handleToggleSwitcherSticky = useCallback(() => {
    const next = !switcherStickyRef.current;
    switcherStickyRef.current = next;
    setSwitcherStickyMode(next);
    void invoke("set_switcher_sticky_mode", { sticky: next }).catch((err) =>
      recordDiagnosticError("switcher.set_sticky", err),
    );
  }, []);

  const safeSelectedIndex = clampSwitcherIndex(
    switcherSelectedIndex,
    filteredSwitcherWindows.length,
  );

  return useMemo(
    () => ({
      filteredSwitcherWindows,
      switcherSelectedIndex: safeSelectedIndex,
      switcherFilterQuery,
      switcherStickyMode,
      switcherPreviewsByHwnd,
      switcherLoadingPreviews,
      switcherOpenedAtRef,
      openSwitcherSession,
      stepSwitcherSession,
      resetSwitcherUiState,
      commitSwitcherWindow,
      handleSwitcherKeyDown,
      clearSwitcherPreviews,
      handleSelectSwitcherIndex,
      handleCloseSwitcherWindowItem,
      handleClearSwitcherFilter,
      handleToggleSwitcherSticky,
    }),
    [
      filteredSwitcherWindows,
      safeSelectedIndex,
      switcherFilterQuery,
      switcherStickyMode,
      switcherPreviewsByHwnd,
      switcherLoadingPreviews,
      openSwitcherSession,
      stepSwitcherSession,
      resetSwitcherUiState,
      commitSwitcherWindow,
      handleSwitcherKeyDown,
      clearSwitcherPreviews,
      handleSelectSwitcherIndex,
      handleCloseSwitcherWindowItem,
      handleClearSwitcherFilter,
      handleToggleSwitcherSticky,
    ],
  );
}
