import { useCallback, useEffect, useRef, useState, type Dispatch } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useShellStore } from "@/stores/useShellStore";
import { recordDiagnosticError } from "@/lib/diagnostics";
import {
  SHELL_EVENTS,
  type BatteryDevice,
  type CaffeineStatus,
  type ClipboardItem,
  type DockControlsOpenEvent,
  type DockVisibilityEvent,
  type EdgePeekEvent,
  type EmergencyRestoreEvent,
  type FullscreenEvent,
  type FullscreenMode,
  type MediaState,
  type MicrophoneStatus,
  type NotificationsState,
  type PrivacyIndicatorState,
  type ShellNotification,
  type StartPomodoroEvent,
  type StashItem,
  type SystemBrightnessEvent,
  type SystemVolumeEvent,
} from "@/types/ipc";
import type { StashSubTab } from "../components/StashView";
import {
  computeTopPillVisibility,
  createEmergencyRestoreToast,
  detectBatteryToastEvent,
  type PillTabId,
} from "../topPillHelpers";
import {
  HARDWARE_HUD_DURATION_MS,
  INCOMING_NOTIFICATION_DURATION_MS,
  SYSTEM_TOAST_DURATION_MS,
  type HardwareHudState,
  type PillToastPayload,
  type TopPillMachineAction,
  type TopPillResolvedMode,
} from "../topPillStateMachine";

const DEFAULT_NOTIFICATIONS_STATE: NotificationsState = {
  items: [],
  unreadCount: 0,
  dndEnabled: false,
};

interface UseTopPillEventsParams {
  hostMode?: "standalone" | "embedded-top-split";
  isPillVisible: boolean;
  isManualExpanded: boolean;
  resolvedMode: TopPillResolvedMode;
  incomingNotification: ShellNotification | null;
  hardwareHud: HardwareHudState | null;
  dispatch: Dispatch<TopPillMachineAction>;
  selectTab: (nextTab: PillTabId, forcedDirection?: -1 | 1) => void;
  setStashSubTab: (subTab: StashSubTab) => void;
  onStartPomodoro: (payload: StartPomodoroEvent) => void;
  onClearPendingClose: () => void;
}

export function useTopPillEvents({
  hostMode = "standalone",
  isPillVisible,
  isManualExpanded,
  resolvedMode,
  incomingNotification,
  hardwareHud,
  dispatch,
  selectTab,
  setStashSubTab,
  onStartPomodoro,
  onClearPendingClose,
}: UseTopPillEventsParams) {
  const [dragHoverCount, setDragHoverCount] = useState(0);
  const [notificationsState, setNotificationsState] = useState<NotificationsState>(
    DEFAULT_NOTIFICATIONS_STATE,
  );

  const {
    customization,
    activePillTab,
    setFullscreenHidden,
    setFullscreenMode,
    setAutoHidden,
    setEdgePeeking,
    setMedia,
    setStashItems,
    setClipboardItems,
    setBatteryDevices,
    setCaffeineStatus,
    setMicStatus,
    setPrivacyStatus,
  } = useShellStore();

  const incomingNotifTimerRef = useRef<number | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const hudTimerRef = useRef<number | null>(null);
  const isDraggingOutRef = useRef(false);
  const prevBatteryRef = useRef<BatteryDevice[]>([]);
  const hadBatterySnapshotRef = useRef(false);
  const pillDndEnabledRef = useRef(false);
  const dockControlsOpenRef = useRef(false);
  const hudSeqRef = useRef(0);

  const isEmbedded = hostMode === "embedded-top-split";
  const isPillVisibleRef = useRef(isPillVisible);
  isPillVisibleRef.current = isPillVisible;
  const resolvedModeRef = useRef(resolvedMode);
  resolvedModeRef.current = resolvedMode;
  const customizationRef = useRef(customization);
  customizationRef.current = customization;
  const onStartPomodoroRef = useRef(onStartPomodoro);
  onStartPomodoroRef.current = onStartPomodoro;
  const onClearPendingCloseRef = useRef(onClearPendingClose);
  onClearPendingCloseRef.current = onClearPendingClose;

  const clearIncomingNotifTimer = useCallback(() => {
    if (incomingNotifTimerRef.current !== null) {
      window.clearTimeout(incomingNotifTimerRef.current);
      incomingNotifTimerRef.current = null;
    }
  }, []);

  const scheduleIncomingNotifExpiry = useCallback(
    (id: string, delayMs?: number) => {
      const effectiveDelay =
        delayMs ??
        (customizationRef.current.notificationBannerDurationMs ||
          INCOMING_NOTIFICATION_DURATION_MS);
      clearIncomingNotifTimer();
      incomingNotifTimerRef.current = window.setTimeout(() => {
        incomingNotifTimerRef.current = null;
        dispatch({ type: "DISMISS_INCOMING_NOTIFICATION", id });
      }, effectiveDelay);
    },
    [clearIncomingNotifTimer, dispatch],
  );

  const isSuppressedByFullscreenNow = useCallback(() => {
    const snap = useShellStore.getState();
    const isFs =
      snap.fullscreenMode === "exclusiveGame" ||
      ((snap.isFullscreenHidden || snap.fullscreenMode === "borderlessOrVideo") &&
        snap.customization.autoHidePillInFullscreen);
    return isFs && !snap.isEdgePeeking;
  }, []);

  const showLiveToast = useCallback(
    (payload: PillToastPayload) => {
      // Do not surface non-critical toasts over a fullscreen game/video.
      if (payload.kind !== "emergency-restore" && isSuppressedByFullscreenNow()) {
        return;
      }
      dispatch({
        type: "RECEIVE_SYSTEM_TOAST",
        toast: payload,
        pillDndEnabled: pillDndEnabledRef.current,
      });
      if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
      toastTimerRef.current = window.setTimeout(() => {
        toastTimerRef.current = null;
        dispatch({ type: "EXPIRE_SYSTEM_TOAST" });
      }, SYSTEM_TOAST_DURATION_MS);
    },
    [dispatch, isSuppressedByFullscreenNow],
  );

  const triggerHardwareHud = useCallback(
    (kind: "volume" | "brightness" | "mic", level: number, muted: boolean) => {
      if (isSuppressedByFullscreenNow()) return;
      const hudEnabled = customizationRef.current.hardwareHudEnabled;
      const seq = ++hudSeqRef.current;
      dispatch({
        type: "RECEIVE_HARDWARE_HUD",
        hud: { kind, level, muted, seq },
        dockControlsOpen: dockControlsOpenRef.current,
        hardwareHudEnabled: hudEnabled,
      });
      if (!hudEnabled) return;
      if (hudTimerRef.current !== null) window.clearTimeout(hudTimerRef.current);
      hudTimerRef.current = window.setTimeout(() => {
        hudTimerRef.current = null;
        dispatch({ type: "EXPIRE_HARDWARE_HUD", seq });
      }, HARDWARE_HUD_DURATION_MS);
    },
    [dispatch, isSuppressedByFullscreenNow],
  );

  const applyBatterySnapshot = useCallback(
    (devices: BatteryDevice[]) => {
      const toast = detectBatteryToastEvent(
        prevBatteryRef.current,
        devices,
        hadBatterySnapshotRef.current,
      );
      prevBatteryRef.current = devices;
      hadBatterySnapshotRef.current = true;
      setBatteryDevices(devices);
      if (toast) showLiveToast(toast);
    },
    [setBatteryDevices, showLiveToast],
  );

  useEffect(() => {
    if (!customization.hardwareHudEnabled && hardwareHud !== null) {
      if (hudTimerRef.current !== null) {
        window.clearTimeout(hudTimerRef.current);
        hudTimerRef.current = null;
      }
      dispatch({ type: "EXPIRE_HARDWARE_HUD" });
    }
  }, [customization.hardwareHudEnabled, dispatch, hardwareHud]);

  useEffect(() => {
    if (!customization.notificationExpandEnabled && incomingNotification !== null) {
      clearIncomingNotifTimer();
      dispatch({ type: "DISMISS_INCOMING_NOTIFICATION" });
      void invoke("clear_top_pill_alert_peek").catch((err) =>
        recordDiagnosticError("pill.clear_alert_peek", err),
      );
    }
  }, [clearIncomingNotifTimer, customization.notificationExpandEnabled, dispatch, incomingNotification]);

  useEffect(() => {
    if (
      isManualExpanded &&
      activePillTab === "notifications" &&
      notificationsState.unreadCount > 0
    ) {
      void invoke<NotificationsState>("mark_notifications_read")
        .then(setNotificationsState)
        .catch((err) => recordDiagnosticError("pill.mark_notifications_read", err));
    }
  }, [activePillTab, isManualExpanded, notificationsState.unreadCount]);

  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    void invoke<MediaState>("get_current_media")
      .then((v) => active && setMedia(v))
      .catch((err) => recordDiagnosticError("pill.get_current_media", err));
    void invoke<StashItem[]>("get_stash_items")
      .then((v) => active && setStashItems(v))
      .catch((err) => recordDiagnosticError("pill.get_stash_items", err));
    void invoke<ClipboardItem[]>("get_clipboard_history")
      .then((v) => active && setClipboardItems(v))
      .catch((err) => recordDiagnosticError("pill.get_clipboard_history", err));
    void invoke<BatteryDevice[]>("get_battery_devices")
      .then((v) => active && applyBatterySnapshot(v))
      .catch((err) => recordDiagnosticError("pill.get_battery_devices", err));
    void invoke<NotificationsState>("get_notifications_state")
      .then((initial) => {
        if (!active) return;
        pillDndEnabledRef.current = initial.dndEnabled;
        setNotificationsState(initial);
      })
      .catch((err) => recordDiagnosticError("pill.get_notifications_state", err));

    if (!isEmbedded) {
      void invoke<FullscreenEvent>("get_fullscreen_state")
        .then((initial) => {
          if (!active) return;
          setFullscreenHidden(initial.isFullscreen);
          setFullscreenMode(initial.mode ?? (initial.isFullscreen ? "borderlessOrVideo" : "none"));
        })
        .catch((err) => recordDiagnosticError("pill.get_fullscreen_state", err));
      void invoke<DockVisibilityEvent>("get_dock_visibility_state")
        .then((initial) => {
          if (active) setAutoHidden(initial.autoHidden);
        })
        .catch((err) => recordDiagnosticError("pill.get_dock_visibility_state", err));
      void invoke<CaffeineStatus>("get_caffeine_status")
        .then((v) => active && setCaffeineStatus(v))
        .catch((err) => recordDiagnosticError("pill.get_caffeine_status", err));
      void invoke<MicrophoneStatus>("get_microphone_status")
        .then((v) => active && setMicStatus(v))
        .catch((err) => recordDiagnosticError("pill.get_microphone_status", err));
      void invoke<PrivacyIndicatorState>("get_privacy_status")
        .then((v) => active && setPrivacyStatus(v))
        .catch((err) => recordDiagnosticError("pill.get_privacy_status", err));
    }

    const register = <T,>(eventName: string, handler: (payload: T) => void) => {
      void listen<T>(eventName, (event) => {
        if (active) handler(event.payload);
      })
        .then((unlisten) => (active ? unlisteners.push(unlisten) : unlisten()))
        .catch((err) => recordDiagnosticError(`pill.listen.${eventName}`, err));
    };

    register<MediaState>(SHELL_EVENTS.MEDIA_CHANGED, setMedia);
    register<StashItem[]>(SHELL_EVENTS.STASH_UPDATED, setStashItems);
    register<ClipboardItem[]>(SHELL_EVENTS.CLIPBOARD_UPDATED, setClipboardItems);
    register<BatteryDevice[]>(SHELL_EVENTS.BATTERY_UPDATED, applyBatterySnapshot);
    register<MicrophoneStatus>(SHELL_EVENTS.MIC_STATUS_CHANGED, (payload) => {
      setMicStatus(payload);
      if (payload.available) {
        triggerHardwareHud("mic", payload.muted ? 0 : 100, payload.muted);
      }
    });
    register<NotificationsState>(SHELL_EVENTS.NOTIFICATIONS_UPDATED, (payload) => {
      pillDndEnabledRef.current = payload.dndEnabled;
      setNotificationsState(payload);
    });
    register<ShellNotification>(SHELL_EVENTS.NOTIFICATION_ARRIVED, (notif) => {
      if (isSuppressedByFullscreenNow()) {
        return;
      }
      const currentMode = resolvedModeRef.current;
      const expandEnabled = customizationRef.current.notificationExpandEnabled;
      dispatch({
        type: "RECEIVE_INCOMING_NOTIFICATION",
        notification: notif,
        pillDndEnabled: pillDndEnabledRef.current,
        notificationExpandEnabled: expandEnabled,
      });
      if (
        expandEnabled &&
        !pillDndEnabledRef.current &&
        currentMode !== "manualExpanded" &&
        currentMode !== "pomodoroAlert"
      ) {
        scheduleIncomingNotifExpiry(notif.id, customizationRef.current.notificationBannerDurationMs);
      }
    });
    register<SystemVolumeEvent>(SHELL_EVENTS.SYSTEM_VOLUME_CHANGED, (p) =>
      triggerHardwareHud("volume", p.level, p.muted),
    );
    register<SystemBrightnessEvent>(SHELL_EVENTS.SYSTEM_BRIGHTNESS_CHANGED, (p) =>
      triggerHardwareHud("brightness", p.level, false),
    );
    register<DockControlsOpenEvent>(SHELL_EVENTS.DOCK_CONTROLS_OPEN_CHANGED, (p) => {
      dockControlsOpenRef.current = p.open;
    });
    register<EmergencyRestoreEvent>(SHELL_EVENTS.EMERGENCY_RESTORE_TRIGGERED, (p) =>
      showLiveToast(createEmergencyRestoreToast(p.message)),
    );
    register<StartPomodoroEvent>(SHELL_EVENTS.START_POMODORO, (p) => onStartPomodoroRef.current(p));

    if (!isEmbedded) {
      register<CaffeineStatus>(SHELL_EVENTS.CAFFEINE_STATUS_CHANGED, setCaffeineStatus);
      register<PrivacyIndicatorState>(SHELL_EVENTS.PRIVACY_STATUS_CHANGED, setPrivacyStatus);
      register<FullscreenEvent>(SHELL_EVENTS.FULLSCREEN_CHANGED, (payload) => {
        const hidden = payload.isFullscreen;
        const mode: FullscreenMode = payload.mode ?? (hidden ? "borderlessOrVideo" : "none");
        setFullscreenHidden(hidden);
        setFullscreenMode(mode);
        if (mode === "exclusiveGame" || (hidden && customizationRef.current.autoHidePillInFullscreen)) {
          dispatch({ type: "FULLSCREEN_HIDDEN" });
        }
        if (mode !== "borderlessOrVideo") setEdgePeeking(false);
      });
      register<EdgePeekEvent>(SHELL_EVENTS.TOP_PILL_PEEK_CHANGED, (payload) => {
        setEdgePeeking(payload.peeking);
        if (!payload.peeking) {
          dispatch({ type: "FULLSCREEN_HIDDEN" });
          dispatch({ type: "DISMISS_INCOMING_NOTIFICATION" });
        }
      });
      register<DockVisibilityEvent>(SHELL_EVENTS.DOCK_VISIBILITY_CHANGED, (payload) => {
        setAutoHidden(payload.autoHidden);
      });
    }

    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const visibleNow = isEmbedded
          ? isPillVisibleRef.current
          : computeTopPillVisibility({
              fullscreenHidden: useShellStore.getState().isFullscreenHidden,
              fullscreenMode: useShellStore.getState().fullscreenMode,
              edgePeeking: useShellStore.getState().isEdgePeeking,
              autoHidePillInFullscreen: useShellStore.getState().customization.autoHidePillInFullscreen,
              idleAutoHide: useShellStore.getState().customization.topPillIdleAutoHide,
              edgeIndicatorMode: useShellStore.getState().customization.edgeIndicatorMode,
            }).isPillVisible;
        if (!active || !visibleNow) return;
        const payload = event.payload;
        if (payload.type === "enter") {
          dispatch({ type: "SET_DRAG_HOVERING", hovering: true });
          setDragHoverCount(payload.paths.length);
          setStashSubTab("files");
        } else if (payload.type === "over") {
          dispatch({ type: "SET_DRAG_HOVERING", hovering: true });
        } else if (payload.type === "leave") {
          dispatch({ type: "SET_DRAG_HOVERING", hovering: false });
          setDragHoverCount(0);
        } else if (payload.type === "drop") {
          dispatch({ type: "SET_DRAG_HOVERING", hovering: false });
          setDragHoverCount(0);
          if (payload.paths.length > 0) {
            void Promise.allSettled(payload.paths.map((path) => invoke<StashItem>("add_stash_item", { path })))
              .then(() => invoke<StashItem[]>("get_stash_items"))
              .then((fresh) => {
                if (!active) return;
                setStashItems(fresh);
                setStashSubTab("files");
                selectTab("stash");
                dispatch({ type: "OPEN_MANUAL" });
              })
              .catch((err) => recordDiagnosticError("pill.stash_drop", err));
          }
        }
      })
      .then((unlisten) => (active ? unlisteners.push(unlisten) : unlisten()))
      .catch((err) => recordDiagnosticError("pill.drag_drop_listen", err));

    return () => {
      active = false;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [
    applyBatterySnapshot, dispatch, isEmbedded, isSuppressedByFullscreenNow, scheduleIncomingNotifExpiry, selectTab,
    setAutoHidden, setCaffeineStatus, setClipboardItems, setEdgePeeking, setFullscreenHidden,
    setFullscreenMode, setMedia, setMicStatus, setPrivacyStatus, setStashItems, setStashSubTab,
    showLiveToast, triggerHardwareHud,
  ]);

  useEffect(() => {
    return () => {
      if (incomingNotifTimerRef.current !== null) window.clearTimeout(incomingNotifTimerRef.current);
      if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
      if (hudTimerRef.current !== null) window.clearTimeout(hudTimerRef.current);
    };
  }, []);

  const handleDismissIncomingNotification = useCallback(
    (id: string) => {
      clearIncomingNotifTimer();
      dispatch({ type: "DISMISS_INCOMING_NOTIFICATION", id });
      void invoke("clear_top_pill_alert_peek").catch((err) =>
        recordDiagnosticError("pill.clear_alert_peek", err),
      );
      void invoke<NotificationsState>("dismiss_notification", { id })
        .then(setNotificationsState)
        .catch((err) => recordDiagnosticError("pill.dismiss_notification", err));
    },
    [clearIncomingNotifTimer, dispatch],
  );

  const handleToggleDnd = useCallback(() => {
    const nextDnd = !notificationsState.dndEnabled;
    pillDndEnabledRef.current = nextDnd;
    setNotificationsState((prev) => ({ ...prev, dndEnabled: nextDnd }));
    void invoke<NotificationsState>("set_dnd_enabled", { enabled: nextDnd })
      .then((fresh) => {
        pillDndEnabledRef.current = fresh.dndEnabled;
        setNotificationsState(fresh);
      })
      .catch((err) => recordDiagnosticError("pill.set_dnd_enabled", err));
  }, [notificationsState.dndEnabled]);

  const handleDismissNotification = useCallback((id: string) => {
    setNotificationsState((prev) => ({ ...prev, items: prev.items.filter((item) => item.id !== id) }));
    void invoke<NotificationsState>("dismiss_notification", { id })
      .then(setNotificationsState)
      .catch((err) => recordDiagnosticError("pill.dismiss_notification", err));
  }, []);

  const handleClearAllNotifications = useCallback(() => {
    setNotificationsState((prev) => ({ ...prev, items: [], unreadCount: 0 }));
    void invoke<NotificationsState>("clear_all_notifications")
      .then(setNotificationsState)
      .catch((err) => recordDiagnosticError("pill.clear_all_notifications", err));
  }, []);

  const handleStartDragOut = useCallback((path: string) => {
    isDraggingOutRef.current = true;
    onClearPendingCloseRef.current();
    void invoke<string>("start_stash_drag", { paths: [path] })
      .catch((err) => recordDiagnosticError("pill.start_stash_drag", err))
      .finally(() => {
        isDraggingOutRef.current = false;
      });
  }, []);

  const handleRefreshBatteries = useCallback(() => {
    void invoke<BatteryDevice[]>("get_battery_devices")
      .then(applyBatterySnapshot)
      .catch((err) => recordDiagnosticError("pill.get_battery_devices", err));
  }, [applyBatterySnapshot]);

  return {
    dragHoverCount,
    notificationsState,
    isDraggingOutRef,
    clearIncomingNotifTimer,
    scheduleIncomingNotifExpiry,
    showLiveToast,
    handleDismissIncomingNotification,
    handleToggleDnd,
    handleDismissNotification,
    handleClearAllNotifications,
    handleStartDragOut,
    handleRefreshBatteries,
  };
}
