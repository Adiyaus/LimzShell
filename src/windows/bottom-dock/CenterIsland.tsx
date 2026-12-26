import { lazy, Suspense, useCallback, useRef, useState, type RefObject } from "react";
import { AnimatePresence, m } from "framer-motion";
import { resolveShellSpringPresets } from "@/stores/shellCustomization";
import type {
  BottomDockLayoutMode,
  InstalledApp,
  PinnedAppConfig,
  RunningApp,
  ShellAnimationStyle,
  ShellSizePreset,
  WindowPreview,
} from "@/types/ipc";
import { CenterDock } from "./CenterDock";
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

const loadCenterSearchPanel = () =>
  import("./CenterSearchPanel").then((mod) => ({ default: mod.CenterSearchPanel }));
const loadCenterSwitcherPanel = () =>
  import("./CenterSwitcherPanel").then((mod) => ({ default: mod.CenterSwitcherPanel }));

const CenterSearchPanel = lazy(loadCenterSearchPanel);
const CenterSwitcherPanel = lazy(loadCenterSwitcherPanel);

export function preloadCenterSearchPanel() {
  void loadCenterSearchPanel();
}

export function preloadCenterSwitcherPanel() {
  void loadCenterSwitcherPanel();
}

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
  scalePercent?: number;
  layoutMode?: BottomDockLayoutMode;
  animationStyle: ShellAnimationStyle;
  maxCenterWidth: number;
  maxDockWidthPx?: number;
  unfoldDirection?: "up" | "down";
  horizontalAlign?: "left" | "center" | "right";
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
  onContextMenuOpen: (item: DockDisplayItem | null, clientX: number, clientY: number) => void;
  onReorderPinnedApps: (fromIndex: number, toIndex: number) => void;
  onBoundsChange: () => void;
  onSettled: () => void;
}

export function CenterIsland({
  islandRef,
  mode,
  sizePreset,
  scalePercent = 100,
  layoutMode,
  animationStyle,
  maxCenterWidth,
  maxDockWidthPx,
  unfoldDirection = "up",
  horizontalAlign = "center",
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
  const wrapperRef = useRef<HTMLDivElement | null>(null);
  const [tooltip, setTooltip] = useState<{ label: string; localX: number } | null>(null);

  const handleTooltipChange = useCallback(
    (next: { label: string; clientCenterX: number } | null) => {
      if (!next || mode !== "idle") {
        setTooltip(null);
        return;
      }
      const anchorRect =
        wrapperRef.current?.getBoundingClientRect() ?? islandRef.current?.getBoundingClientRect();
      const localX = anchorRect ? next.clientCenterX - anchorRect.left : 0;
      setTooltip({ label: next.label, localX });
    },
    [islandRef, mode],
  );

  const windowCount = previewData
    ? Math.max(1, Math.min(PREVIEW_MAX_WINDOWS, previewData.item.windows.length))
    : 1;
  const previewShelfWidth =
    mode === "preview" && previewData ? computePreviewCardWidth(windowCount) + 28 : 0;

  const searchExpandedWidth = Math.min(620, Math.max(480, maxCenterWidth));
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
        ? 204
        : 226
      : mode === "search"
        ? 356
        : mode === "switcher"
          ? 218
          : 0;

  const sizeMetrics = getBottomDockSizeMetrics(sizePreset, scalePercent, layoutMode);
  const springs = resolveShellSpringPresets(animationStyle);

  const morphTransition =
    mode === "switcher"
      ? springs.switcherTransition
      : mode === "search"
        ? springs.searchTransition
        : springs.islandTransition;

  const isExpanded =
    (mode === "preview" && previewData !== null) || mode === "search" || mode === "switcher";

  const isUnfoldDown = unfoldDirection === "down";

  return (
    <div
      ref={wrapperRef}
      onPointerEnter={preloadCenterSwitcherPanel}
      className={`relative flex flex-col ${
        horizontalAlign === "left"
          ? "items-start"
          : horizontalAlign === "right"
            ? "items-end"
            : "items-center"
      }`}
    >
      {/* Unclipped hover label rendered only while Center Island is idle */}
      <AnimatePresence>
        {mode === "idle" && tooltip && (
          <m.div
            key={tooltip.label}
            initial={{ opacity: 0, y: isUnfoldDown ? -4 : 4, scale: 0.95 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: isUnfoldDown ? -2 : 2, scale: 0.96 }}
            transition={springs.isReduced ? springs.contentTransition : springs.microButton}
            style={{
              ...(isUnfoldDown
                ? { top: sizeMetrics.islandIdleHeight + 8 }
                : { bottom: sizeMetrics.islandIdleHeight + 8 }),
              left: tooltip.localX,
              transform: "translateX(-50%)",
              willChange: "transform, opacity",
            }}
            className="glass-surface glass-border pointer-events-none absolute z-30 max-w-[232px] truncate whitespace-nowrap rounded-[var(--shell-radius-sm)] px-3 py-1.5 text-[13px] font-medium tracking-[-0.01em] text-[var(--shell-text-primary)]"
          >
            {tooltip.label}
          </m.div>
        )}
      </AnimatePresence>

      <MorphingIslandShell
        islandRef={islandRef}
        isExpanded={isExpanded}
        expandedKey={mode}
        expandedWidth={expandedWidth}
        fallbackExpandedHeight={fallbackExpandedHeight}
        sizePreset={sizePreset}
        scalePercent={scalePercent}
        fullBarAlign="center"
        unfoldDirection={unfoldDirection}
        horizontalAlign={horizontalAlign}
        morphTransition={morphTransition}
        contentRevealTransition={springs.contentTransition}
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
            <Suspense fallback={null}>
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
            </Suspense>
          ) : mode === "switcher" ? (
            <Suspense fallback={null}>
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
            </Suspense>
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
            scalePercent={scalePercent}
            layoutMode={layoutMode}
            animationStyle={animationStyle}
            maxWidthPx={maxDockWidthPx}
            onIconHoverStart={onIconHoverStart}
            onIconHoverEnd={onIconHoverEnd}
            onIconAction={onIconAction}
            onTooltipChange={handleTooltipChange}
            onContextMenuOpen={onContextMenuOpen}
            onReorderPinnedApps={onReorderPinnedApps}
            onLauncherHover={preloadCenterSearchPanel}
          />
        }
      />
    </div>
  );
}
