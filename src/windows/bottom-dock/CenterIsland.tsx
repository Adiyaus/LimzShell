import { useCallback, useState, type RefObject } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { resolveShellSpringPresets } from "@/stores/shellCustomization";
import type {
  InstalledApp,
  PinnedAppConfig,
  RunningApp,
  ShellAnimationStyle,
  ShellSizePreset,
  WindowPreview,
} from "@/types/ipc";
import { CenterDock } from "./CenterDock";
import { CenterSearchPanel } from "./CenterSearchPanel";
import { CenterSwitcherPanel } from "./CenterSwitcherPanel";
import { DockWindowPreviewShelf } from "./DockWindowPreviewCard";
import { MorphingIslandShell } from "./MorphingIslandShell";
import {
  PREVIEW_MAX_WINDOWS,
  computePreviewCardWidth,
  getBottomDockSizeMetrics,
  type CenterIslandMode,
  type DockDisplayItem,
} from "./dockHelpers";
import { computeSwitcherDeckWidth } from "./switcherHelpers";

export interface CenterPreviewData {
  item: DockDisplayItem;
  resolvedIcon: string | null;
  offsetFromCenter: number;
  previews: WindowPreview[];
  loading: boolean;
}

export interface CenterSearchData {
  openSeq: number;
  apps: InstalledApp[];
  loadingApps: boolean;
  refreshingApps: boolean;
  onRefreshApps: () => void;
  onCloseSearch: () => void;
  onItemExecuted: () => void;
  onTogglePinApp: (app: InstalledApp) => void;
}

export interface CenterSwitcherData {
  windows: RunningApp[];
  selectedIndex: number;
  filterQuery: string;
  stickyMode: boolean;
  previewsByHwnd: Record<number, WindowPreview>;
  loadingPreviews: boolean;
  onSelectIndex: (idx: number, hwnd: number) => void;
  onCommitWindow: (hwnd: number) => void;
  onCloseWindowItem: (hwnd: number) => void;
  onClearFilter: () => void;
  onToggleSticky: () => void;
}

interface CenterIslandProps {
  islandRef: RefObject<HTMLDivElement | null>;
  mode: CenterIslandMode;
  sizePreset: ShellSizePreset;
  animationStyle: ShellAnimationStyle;
  maxCenterWidth: number;
  previewData: CenterPreviewData | null;
  searchData: CenterSearchData;
  switcherData: CenterSwitcherData;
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
  onReorderPinnedApps: (fromIndex: number, toIndex: number) => void;
  onBoundsChange: () => void;
  onSettled: () => void;
}

export function CenterIsland({
  islandRef,
  mode,
  sizePreset,
  animationStyle,
  maxCenterWidth,
  previewData,
  searchData,
  switcherData,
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
  onReorderPinnedApps,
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

  const searchExpandedWidth = Math.min(584, Math.max(460, maxCenterWidth));
  const switcherExpandedWidth = computeSwitcherDeckWidth(
    switcherData.windows.length,
    maxCenterWidth,
  );

  const expandedWidth =
    mode === "preview"
      ? previewShelfWidth
      : mode === "search"
        ? searchExpandedWidth
        : mode === "switcher"
          ? switcherExpandedWidth
          : 0;

  const fallbackExpandedHeight =
    mode === "preview"
      ? windowCount > 1
        ? 194
        : 216
      : mode === "search"
        ? 320
        : mode === "switcher"
          ? 204
          : 0;

  const sizeMetrics = getBottomDockSizeMetrics(sizePreset);
  const springs = resolveShellSpringPresets(animationStyle);

  const morphTransition =
    mode === "switcher"
      ? springs.switcherMorph
      : mode === "search"
        ? springs.searchMorph
        : springs.islandMorph;

  const isExpanded =
    (mode === "preview" && previewData !== null) ||
    mode === "search" ||
    mode === "switcher";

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
            transition={springs.microButton}
            style={{
              bottom: sizeMetrics.islandIdleHeight + 6,
              left: tooltip.localX,
              transform: "translateX(-50%)",
              willChange: "transform, opacity",
            }}
            className="pointer-events-none absolute z-30 max-w-[210px] truncate whitespace-nowrap rounded-lg border border-white/12 bg-[#0a0a0e] px-2.5 py-1 text-[10px] font-medium text-white shadow-[0_8px_22px_rgba(0,0,0,0.88)]"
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
        sizePreset={sizePreset}
        morphTransition={morphTransition}
        contentRevealTransition={springs.contentReveal}
        onMouseLeave={() => {
          setTooltip(null);
          if (mode === "preview") {
            onPreviewMouseLeave();
          }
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
          ) : mode === "search" ? (
            <CenterSearchPanel
              isOpen
              openSeq={searchData.openSeq}
              apps={searchData.apps}
              pinnedApps={pinnedApps}
              loadingApps={searchData.loadingApps}
              refreshingApps={searchData.refreshingApps}
              onRefreshApps={searchData.onRefreshApps}
              onCloseSearch={searchData.onCloseSearch}
              onItemExecuted={searchData.onItemExecuted}
              onTogglePinApp={searchData.onTogglePinApp}
            />
          ) : mode === "switcher" ? (
            <CenterSwitcherPanel
              windows={switcherData.windows}
              selectedIndex={switcherData.selectedIndex}
              filterQuery={switcherData.filterQuery}
              stickyMode={switcherData.stickyMode}
              previewsByHwnd={switcherData.previewsByHwnd}
              loadingPreviews={switcherData.loadingPreviews}
              onSelectIndex={switcherData.onSelectIndex}
              onCommitWindow={switcherData.onCommitWindow}
              onCloseWindowItem={switcherData.onCloseWindowItem}
              onClearFilter={switcherData.onClearFilter}
              onToggleSticky={switcherData.onToggleSticky}
            />
          ) : null
        }
        bottomBar={
          <CenterDock
            pinnedApps={pinnedApps}
            runningApps={runningApps}
            importedIcons={importedIcons}
            activePreviewKey={previewData?.item.key ?? null}
            isSearchOpen={mode === "search"}
            sizePreset={sizePreset}
            animationStyle={animationStyle}
            onIconHoverStart={onIconHoverStart}
            onIconHoverEnd={onIconHoverEnd}
            onIconAction={onIconAction}
            onTooltipChange={handleTooltipChange}
            onContextMenuOpen={onContextMenuOpen}
            onReorderPinnedApps={onReorderPinnedApps}
          />
        }
      />
    </div>
  );
}
