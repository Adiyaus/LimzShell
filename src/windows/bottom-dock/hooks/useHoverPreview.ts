import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { PinnedAppConfig, RunningApp, WindowPreview } from "@/types/ipc";
import type { CenterPreviewData } from "../CenterIsland";
import { buildDockItems, collectPreviewHwnds, type DockDisplayItem } from "../dockHelpers";

const PREVIEW_OPEN_DELAY_MS = 145;
const PREVIEW_WARM_IPC_DEBOUNCE_MS = 50;
const PREVIEW_CLOSE_GRACE_MS = 180;

interface UseHoverPreviewParams {
  canShowPreview: boolean;
  centerIslandRef: RefObject<HTMLDivElement | null>;
  pinnedApps: PinnedAppConfig[];
  runningApps: RunningApp[];
}

export function useHoverPreview({
  canShowPreview,
  centerIslandRef,
  pinnedApps,
  runningApps,
}: UseHoverPreviewParams) {
  const [hoverPreview, setHoverPreview] = useState<CenterPreviewData | null>(null);

  const previewOpenTimerRef = useRef<number | null>(null);
  const previewIpcTimerRef = useRef<number | null>(null);
  const previewCloseTimerRef = useRef<number | null>(null);
  const previewRequestSeqRef = useRef(0);
  const hoverPreviewRef = useRef<CenterPreviewData | null>(null);
  const activeTargetKeyRef = useRef<string | null>(null);
  const activeTargetHwndsRef = useRef<number[]>([]);
  const ipcStartedKeyRef = useRef<string | null>(null);
  const canShowPreviewRef = useRef(canShowPreview);
  canShowPreviewRef.current = canShowPreview;

  const clearPreviewTimers = useCallback(() => {
    if (previewOpenTimerRef.current !== null) {
      window.clearTimeout(previewOpenTimerRef.current);
      previewOpenTimerRef.current = null;
    }
    if (previewIpcTimerRef.current !== null) {
      window.clearTimeout(previewIpcTimerRef.current);
      previewIpcTimerRef.current = null;
    }
    if (previewCloseTimerRef.current !== null) {
      window.clearTimeout(previewCloseTimerRef.current);
      previewCloseTimerRef.current = null;
    }
  }, []);

  const closeHoverPreviewImmediately = useCallback(() => {
    clearPreviewTimers();
    previewRequestSeqRef.current += 1;
    activeTargetKeyRef.current = null;
    activeTargetHwndsRef.current = [];
    ipcStartedKeyRef.current = null;
    hoverPreviewRef.current = null;
    setHoverPreview(null);
  }, [clearPreviewTimers]);

  useEffect(() => {
    return () => {
      clearPreviewTimers();
    };
  }, [clearPreviewTimers]);

  useEffect(() => {
    const current = hoverPreviewRef.current;
    if (!current) return;
    const { pinnedItems, runningUnpinnedItems } = buildDockItems(pinnedApps, runningApps);
    const updated = [...pinnedItems, ...runningUnpinnedItems].find(
      (candidate) => candidate.key === current.item.key,
    );
    if (!updated || !updated.isRunning || updated.windows.length === 0) {
      closeHoverPreviewImmediately();
      return;
    }
    activeTargetHwndsRef.current = collectPreviewHwnds(updated);
    setHoverPreview((prev) => {
      if (!prev || prev.item.key !== updated.key) return prev;
      const next = { ...prev, item: updated };
      hoverPreviewRef.current = next;
      return next;
    });
  }, [pinnedApps, runningApps, closeHoverPreviewImmediately]);

  const computeOffsetFromCenter = useCallback(
    (clientCenterX: number): number => {
      const centerRect = centerIslandRef.current?.getBoundingClientRect();
      if (!centerRect) return 0;
      return clientCenterX - (centerRect.left + centerRect.width / 2);
    },
    [centerIslandRef],
  );

  const fetchPreviewsForTarget = useCallback((item: DockDisplayItem) => {
    const hwnds = collectPreviewHwnds(item);
    const targetKey = item.key;
    activeTargetKeyRef.current = targetKey;
    activeTargetHwndsRef.current = hwnds;
    ipcStartedKeyRef.current = targetKey;

    if (hwnds.length === 0) {
      setHoverPreview((prev) => {
        if (!prev || prev.item.key !== targetKey) return prev;
        const next = { ...prev, previews: [], loading: false };
        hoverPreviewRef.current = next;
        return next;
      });
      return;
    }

    const reqId = ++previewRequestSeqRef.current;
    const allowedHwnds = new Set(hwnds);

    void invoke<WindowPreview[]>("get_app_window_previews", { hwnds })
      .then((previews) => {
        if (
          previewRequestSeqRef.current !== reqId ||
          activeTargetKeyRef.current !== targetKey
        ) {
          return;
        }
        const activeAllowed = new Set(activeTargetHwndsRef.current);
        const filtered = previews.filter(
          (p) => allowedHwnds.has(p.hwnd) && activeAllowed.has(p.hwnd),
        );
        setHoverPreview((prev) => {
          if (!prev || prev.item.key !== targetKey) return prev;
          const next = { ...prev, previews: filtered, loading: false };
          hoverPreviewRef.current = next;
          return next;
        });
      })
      .catch(() => {
        if (
          previewRequestSeqRef.current !== reqId ||
          activeTargetKeyRef.current !== targetKey
        ) {
          return;
        }
        setHoverPreview((prev) => {
          if (!prev || prev.item.key !== targetKey) return prev;
          const next = { ...prev, loading: false };
          hoverPreviewRef.current = next;
          return next;
        });
      });
  }, []);

  const schedulePreviewClose = useCallback(() => {
    if (previewCloseTimerRef.current !== null) {
      window.clearTimeout(previewCloseTimerRef.current);
    }
    previewCloseTimerRef.current = window.setTimeout(() => {
      closeHoverPreviewImmediately();
    }, PREVIEW_CLOSE_GRACE_MS);
  }, [closeHoverPreviewImmediately]);

  const handleIconHoverStart = useCallback(
    (item: DockDisplayItem, clientCenterX: number, resolvedIcon: string | null) => {
      if (!canShowPreviewRef.current) {
        return;
      }

      if (!item.isRunning) {
        if (previewOpenTimerRef.current !== null) {
          window.clearTimeout(previewOpenTimerRef.current);
          previewOpenTimerRef.current = null;
        }
        if (previewIpcTimerRef.current !== null) {
          window.clearTimeout(previewIpcTimerRef.current);
          previewIpcTimerRef.current = null;
        }
        if (hoverPreviewRef.current !== null && previewCloseTimerRef.current === null) {
          schedulePreviewClose();
        }
        return;
      }

      if (previewCloseTimerRef.current !== null) {
        window.clearTimeout(previewCloseTimerRef.current);
        previewCloseTimerRef.current = null;
      }
      if (previewOpenTimerRef.current !== null) {
        window.clearTimeout(previewOpenTimerRef.current);
        previewOpenTimerRef.current = null;
      }

      const offsetFromCenter = computeOffsetFromCenter(clientCenterX);

      if (hoverPreviewRef.current !== null) {
        if (activeTargetKeyRef.current === item.key) {
          if (Math.abs(hoverPreviewRef.current.offsetFromCenter - offsetFromCenter) > 1) {
            const updated: CenterPreviewData = {
              ...hoverPreviewRef.current,
              item,
              resolvedIcon,
              offsetFromCenter,
            };
            hoverPreviewRef.current = updated;
            setHoverPreview(updated);
          }
          if (
            ipcStartedKeyRef.current !== item.key &&
            previewIpcTimerRef.current === null
          ) {
            previewIpcTimerRef.current = window.setTimeout(() => {
              previewIpcTimerRef.current = null;
              if (!canShowPreviewRef.current || activeTargetKeyRef.current !== item.key) {
                return;
              }
              fetchPreviewsForTarget(item);
            }, PREVIEW_WARM_IPC_DEBOUNCE_MS);
          }
          return;
        }

        if (previewIpcTimerRef.current !== null) {
          window.clearTimeout(previewIpcTimerRef.current);
          previewIpcTimerRef.current = null;
        }
        previewRequestSeqRef.current += 1;
        activeTargetKeyRef.current = item.key;
        activeTargetHwndsRef.current = collectPreviewHwnds(item);
        ipcStartedKeyRef.current = null;

        const nextPreview: CenterPreviewData = {
          item,
          resolvedIcon,
          offsetFromCenter,
          previews: [],
          loading: true,
        };
        hoverPreviewRef.current = nextPreview;
        setHoverPreview(nextPreview);

        previewIpcTimerRef.current = window.setTimeout(() => {
          previewIpcTimerRef.current = null;
          if (!canShowPreviewRef.current || activeTargetKeyRef.current !== item.key) {
            return;
          }
          fetchPreviewsForTarget(item);
        }, PREVIEW_WARM_IPC_DEBOUNCE_MS);
        return;
      }

      if (previewIpcTimerRef.current !== null) {
        window.clearTimeout(previewIpcTimerRef.current);
        previewIpcTimerRef.current = null;
      }
      previewOpenTimerRef.current = window.setTimeout(() => {
        previewOpenTimerRef.current = null;
        if (!canShowPreviewRef.current) {
          return;
        }
        const freshOffset = computeOffsetFromCenter(clientCenterX);
        activeTargetKeyRef.current = item.key;
        activeTargetHwndsRef.current = collectPreviewHwnds(item);

        const initialPreview: CenterPreviewData = {
          item,
          resolvedIcon,
          offsetFromCenter: freshOffset,
          previews: [],
          loading: true,
        };
        hoverPreviewRef.current = initialPreview;
        setHoverPreview(initialPreview);
        fetchPreviewsForTarget(item);
      }, PREVIEW_OPEN_DELAY_MS);
    },
    [computeOffsetFromCenter, fetchPreviewsForTarget, schedulePreviewClose],
  );

  const handleIconHoverEnd = useCallback(() => {
    if (previewOpenTimerRef.current !== null) {
      window.clearTimeout(previewOpenTimerRef.current);
      previewOpenTimerRef.current = null;
    }
    if (hoverPreviewRef.current !== null) {
      schedulePreviewClose();
    }
  }, [schedulePreviewClose]);

  const handlePreviewMouseEnter = useCallback(() => {
    if (previewCloseTimerRef.current !== null) {
      window.clearTimeout(previewCloseTimerRef.current);
      previewCloseTimerRef.current = null;
    }
  }, []);

  const handleFocusPreviewWindow = useCallback(
    (hwnd: number) => {
      closeHoverPreviewImmediately();
      void invoke("focus_or_toggle_window", { hwnd }).catch(() => {});
    },
    [closeHoverPreviewImmediately],
  );

  const handleClosePreviewWindow = useCallback(
    (hwnd: number) => {
      void invoke("close_window", { hwnd }).catch(() => {});
      const current = hoverPreviewRef.current;
      if (!current) return;
      const remainingWindows = current.item.windows.filter((w) => w.hwnd !== hwnd);
      if (remainingWindows.length === 0) {
        closeHoverPreviewImmediately();
        return;
      }
      const nextItem: DockDisplayItem = {
        ...current.item,
        windows: remainingWindows,
        windowCount: remainingWindows.length,
        hwnd: remainingWindows[0].hwnd,
      };
      activeTargetHwndsRef.current = collectPreviewHwnds(nextItem);
      const nextPreview: CenterPreviewData = {
        ...current,
        item: nextItem,
        previews: current.previews.filter((p) => p.hwnd !== hwnd),
      };
      hoverPreviewRef.current = nextPreview;
      setHoverPreview(nextPreview);
    },
    [closeHoverPreviewImmediately],
  );

  return {
    hoverPreview,
    closeHoverPreviewImmediately,
    schedulePreviewClose,
    handleIconHoverStart,
    handleIconHoverEnd,
    handlePreviewMouseEnter,
    handleFocusPreviewWindow,
    handleClosePreviewWindow,
  };
}
