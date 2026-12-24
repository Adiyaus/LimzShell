import type { RefObject } from "react";
import { motion, type Transition } from "framer-motion";
import {
  IconArrowLeft,
  IconArrowRight,
  IconPin,
  IconPinOff,
  IconPlusSquare,
  IconPower,
  IconRefresh,
  IconSettings,
  IconXCircle,
} from "@/components/icons/ShellIcons";
import { GlassSurface } from "@/components/glass/GlassSurface";
import type { PinnedAppConfig } from "@/types/ipc";
import { getPinnedAppIndex, type DockDisplayItem } from "../dockHelpers";

interface DockContextMenuProps {
  menuRef: RefObject<HTMLDivElement | null>;
  item: DockDisplayItem | null;
  x: number;
  bottomOffsetPx: number;
  unfoldDirection?: "up" | "down";
  transition: Transition;
  pinnedApps: PinnedAppConfig[];
  syncingPins: boolean;
  onSettled: () => void;
  onTogglePin: (item: DockDisplayItem) => void;
  onMovePinnedApp: (appKey: string, direction: "left" | "right") => void;
  onOpenNewInstance: (item: DockDisplayItem) => void;
  onCloseWindow: (item: DockDisplayItem) => void;
  onSyncWindowsPins: () => void;
  onOpenShellSettings: () => void;
  onQuitLimzShell: () => void;
}

export function DockContextMenu({
  menuRef,
  item,
  x,
  bottomOffsetPx,
  unfoldDirection = "up",
  transition,
  pinnedApps,
  syncingPins,
  onSettled,
  onTogglePin,
  onMovePinnedApp,
  onOpenNewInstance,
  onCloseWindow,
  onSyncWindowsPins,
  onOpenShellSettings,
  onQuitLimzShell,
}: DockContextMenuProps) {
  const pinIndex = item?.isPinned ? getPinnedAppIndex(pinnedApps, item.appKey) : -1;
  const canMoveLeft = pinIndex > 0;
  const canMoveRight = pinIndex >= 0 && pinIndex < pinnedApps.length - 1;

  const isUnfoldDown = unfoldDirection === "down";

  return (
    <motion.div
      ref={menuRef}
      initial={{ opacity: 0, y: isUnfoldDown ? -4 : 8, scale: 0.95 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={{ opacity: 0, y: isUnfoldDown ? -2 : 6, scale: 0.96 }}
      transition={transition}
      onAnimationComplete={onSettled}
      style={{
        ...(isUnfoldDown ? { top: bottomOffsetPx } : { bottom: bottomOffsetPx }),
        left: x,
        transformOrigin: isUnfoldDown ? "top center" : "bottom center",
        willChange: "transform, opacity",
      }}
      onClick={(e) => e.stopPropagation()}
      className="absolute z-40"
    >
      <GlassSurface className="w-52 rounded-[var(--shell-radius-control)] p-1.5 text-[13px]">
        <div className="mb-1 truncate border-b border-[var(--shell-divider)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--shell-text-secondary)]">
          {item ? item.name.split(" · ")[0] : "Center Dock"}
        </div>

        {item && (
          <>
            <button
              type="button"
              onClick={() => onTogglePin(item)}
              className="ui-transition flex w-full items-center gap-2 rounded-[var(--shell-radius-inner)] px-2.5 py-1.5 text-left text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            >
              {item.isPinned ? (
                <>
                  <IconPinOff className="h-4 w-4 text-[var(--shell-text-secondary)]" />
                  <span>Unpin from Dock</span>
                </>
              ) : (
                <>
                  <IconPin className="h-4 w-4 text-[var(--shell-text-secondary)]" />
                  <span>Pin to Dock</span>
                </>
              )}
            </button>

            {item.isPinned && (
              <div className="my-0.5 flex items-center gap-1">
                <button
                  type="button"
                  disabled={!canMoveLeft}
                  onClick={() => onMovePinnedApp(item.appKey, "left")}
                  className="ui-transition flex flex-1 items-center justify-center gap-1 rounded-[var(--shell-radius-inner)] px-2 py-1 text-[12px] font-medium text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-35 disabled:hover:bg-transparent"
                >
                  <IconArrowLeft className="h-3.5 w-3.5 text-[var(--shell-text-secondary)]" />
                  <span>Move Left</span>
                </button>
                <button
                  type="button"
                  disabled={!canMoveRight}
                  onClick={() => onMovePinnedApp(item.appKey, "right")}
                  className="ui-transition flex flex-1 items-center justify-center gap-1 rounded-[var(--shell-radius-inner)] px-2 py-1 text-[12px] font-medium text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-35 disabled:hover:bg-transparent"
                >
                  <span>Move Right</span>
                  <IconArrowRight className="h-3.5 w-3.5 text-[var(--shell-text-secondary)]" />
                </button>
              </div>
            )}

            <button
              type="button"
              onClick={() => onOpenNewInstance(item)}
              className="ui-transition flex w-full items-center gap-2 rounded-[var(--shell-radius-inner)] px-2.5 py-1.5 text-left text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            >
              <IconPlusSquare className="h-4 w-4 text-[var(--shell-text-secondary)]" />
              <span>Open New Instance</span>
            </button>

            {item.isRunning && (
              <button
                type="button"
                onClick={() => onCloseWindow(item)}
                className="ui-transition flex w-full items-center gap-2 rounded-[var(--shell-radius-inner)] px-2.5 py-1.5 text-left text-[var(--semantic-crimson)] hover:bg-[var(--semantic-crimson-soft)]"
              >
                <IconXCircle className="h-4 w-4" />
                <span>Close Window</span>
              </button>
            )}

            <div className="my-1 h-px bg-[var(--shell-divider)]" />
          </>
        )}

        <button
          type="button"
          disabled={syncingPins}
          onClick={onSyncWindowsPins}
          className="ui-transition flex w-full items-center gap-2 rounded-[var(--shell-radius-inner)] px-2.5 py-1.5 text-left text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-50"
        >
          <IconRefresh
            className={`h-4 w-4 text-[var(--shell-text-secondary)] ${syncingPins ? "animate-spin" : ""}`}
          />
          <span>Sync Windows Pins</span>
        </button>

        <div className="my-1 h-px bg-[var(--shell-divider)]" />

        <button
          type="button"
          onClick={onOpenShellSettings}
          className="ui-transition flex w-full items-center gap-2 rounded-[var(--shell-radius-inner)] px-2.5 py-1.5 text-left text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
        >
          <IconSettings className="h-4 w-4 text-[var(--shell-text-secondary)]" />
          <span>Shell &amp; Taskbar</span>
        </button>

        <button
          type="button"
          onClick={onQuitLimzShell}
          className="ui-transition flex w-full items-center gap-2 rounded-[var(--shell-radius-inner)] px-2.5 py-1.5 text-left text-[var(--semantic-crimson)] hover:bg-[var(--semantic-crimson-soft)]"
        >
          <IconPower className="h-4 w-4" />
          <span>Restore &amp; Quit</span>
        </button>
      </GlassSurface>
    </motion.div>
  );
}
