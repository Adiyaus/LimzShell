import { useCallback, useState, type RefObject } from "react";
import { AnimatePresence, motion } from "framer-motion";
import type { PinnedAppConfig, RunningApp, WindowPreview } from "@/types/ipc";
import { CenterDock } from "./CenterDock";
import { DockWindowPreviewShelf } from "./DockWindowPreviewCard";
import {
  ISLAND_MICRO_SPRING,
  MorphingIslandShell,
} from "./MorphingIslandShell";
import {
  PREVIEW_MAX_WINDOWS,
  computePreviewCardWidth,
  type CenterIslandMode,
  type DockDisplayItem,
} from "./dockHelpers";

export interface CenterPreviewData {
  item: DockDisplayItem;
  resolvedIcon: string | null;
  offsetFromCenter: number;
  previews: WindowPreview[];
  loading: boolean;
}

interface CenterIslandProps {
  islandRef: RefObject<HTMLDivElement | null>;
  mode: CenterIslandMode;
  previewData: CenterPreviewData | null;
  pinnedApps: PinnedAppConfig[];
  runningApps: RunningApp[];
  importedIcons: Record<string, string>;
  onIconHoverStart: (
    item: DockDisplayItem,
    clientCenterX: number,
    resolvedIcon: string | null,
  ) => void;
  onIconHoverEnd: (item: DockDisplayItem) => void;
  onIconAction: () => void;
  onPreviewMouseEnter: () => void;
  onPreviewMouseLeave: () => void;
  onFocusPreviewWindow: (hwnd: number) => void;
  onClosePreviewWindow: (hwnd: number) => void;
  onContextMenuOpen: (
    item: DockDisplayItem | null,
    clientX: number,
    clientY: number,
  ) => void;
  onBoundsChange: () => void;
  onSettled: () => void;
}

export function CenterIsland({
  islandRef,
  mode,
  previewData,
  pinnedApps,
  runningApps,
  importedIcons,
  onIconHoverStart,
  onIconHoverEnd,
  onIconAction,
  onPreviewMouseEnter,
  onPreviewMouseLeave,
  onFocusPreviewWindow,
  onClosePreviewWindow,
  onContextMenuOpen,
  onBoundsChange,
  onSettled,
}: CenterIslandProps) {
  const [tooltip, setTooltip] = useState<{ label: string; localX: number } | null>(
    null,
  );

  const handleTooltipChange = useCallback(
    (next: { label: string; clientCenterX: number } | null) => {
      if (!next || mode !== "idle") {
        setTooltip(null);
        return;
      }
      const islandRect = islandRef.current?.getBoundingClientRect();
      const localX = islandRect
        ? next.clientCenterX - islandRect.left
        : 0;
      setTooltip({ label: next.label, localX });
    },
    [islandRef, mode],
  );

  const windowCount = previewData
    ? Math.max(1, Math.min(PREVIEW_MAX_WINDOWS, previewData.item.windows.length))
    : 1;
  const previewShelfWidth =
    mode === "preview" && previewData
      ? computePreviewCardWidth(windowCount) + 26
      : 0;

  // Sprint 2 slots ('search' | 'switcher') plug into these width/height/content branches cleanly.
  const expandedWidth =
    mode === "preview"
      ? previewShelfWidth
      : mode === "search"
        ? 640
        : mode === "switcher"
          ? 740
          : 0;

  const fallbackExpandedHeight =
    mode === "preview"
      ? windowCount > 1
        ? 194
        : 216
      : mode === "search" || mode === "switcher"
        ? 340
        : 0;

  const isExpanded = mode === "preview" && previewData !== null;

  return (
    <div className="relative flex flex-col items-center">
      {/* Unclipped hover label rendered only while Center Island is idle */}
      <AnimatePresence>
        {mode === "idle" && tooltip && (
          <motion.div
            key={tooltip.label}
            initial={{ opacity: 0, y: 4, scale: 0.94 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 2, scale: 0.95 }}
            transition={ISLAND_MICRO_SPRING}
            style={{
              left: tooltip.localX,
              transform: "translateX(-50%)",
              willChange: "transform, opacity",
            }}
            className="pointer-events-none absolute bottom-[58px] z-30 max-w-[210px] truncate whitespace-nowrap rounded-lg border border-white/12 bg-[#0a0a0e] px-2.5 py-1 text-[10px] font-medium text-white shadow-[0_8px_22px_rgba(0,0,0,0.88)]"
          >
            {tooltip.label}
          </motion.div>
        )}
      </AnimatePresence>

      <MorphingIslandShell
        islandRef={islandRef}
        isExpanded={isExpanded}
        expandedKey={mode}
        expandedWidth={expandedWidth}
        fallbackExpandedHeight={fallbackExpandedHeight}
        onMouseLeave={() => {
          setTooltip(null);
          onPreviewMouseLeave();
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          onIconAction();
          onContextMenuOpen(null, e.clientX, e.clientY);
        }}
        onBoundsChange={onBoundsChange}
        onSettled={onSettled}
        expandedContent={
          mode === "preview" && previewData ? (
            <DockWindowPreviewShelf
              item={previewData.item}
              resolvedIcon={previewData.resolvedIcon}
              previews={previewData.previews}
              loading={previewData.loading}
              offsetFromCenter={previewData.offsetFromCenter}
              onMouseEnter={onPreviewMouseEnter}
              onMouseLeave={onPreviewMouseLeave}
              onFocusWindow={onFocusPreviewWindow}
              onCloseWindow={onClosePreviewWindow}
            />
          ) : null
        }
        bottomBar={
          <CenterDock
            pinnedApps={pinnedApps}
            runningApps={runningApps}
            importedIcons={importedIcons}
            activePreviewKey={previewData?.item.key ?? null}
            onIconHoverStart={onIconHoverStart}
            onIconHoverEnd={onIconHoverEnd}
            onIconAction={onIconAction}
            onTooltipChange={handleTooltipChange}
            onContextMenuOpen={onContextMenuOpen}
          />
        }
      />
    </div>
  );
}
