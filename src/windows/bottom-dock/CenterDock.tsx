import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AnimatePresence,
  motion,
  useMotionValue,
  useSpring,
  useTransform,
  type MotionValue,
} from "framer-motion";
import { AppWindow } from "lucide-react";
import { DOCK_ICON_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import type { PinnedAppConfig, RunningApp } from "@/types/ipc";
import { buildDockItems, type DockDisplayItem } from "./dockHelpers";

const DOCK_MAGNIFY_SPRING = {
  stiffness: 420,
  damping: 28,
  mass: 0.55,
};

interface CenterDockProps {
  pinnedApps: PinnedAppConfig[];
  runningApps: RunningApp[];
  importedIcons: Record<string, string>;
  activePreviewKey: string | null;
  onIconHoverStart: (
    item: DockDisplayItem,
    clientCenterX: number,
    resolvedIcon: string | null,
  ) => void;
  onIconHoverEnd: (item: DockDisplayItem) => void;
  onIconAction: () => void;
  onContextMenuOpen: (item: DockDisplayItem | null, clientX: number, clientY: number) => void;
}

function WindowsLauncherGlyph() {
  return (
    <svg
      viewBox="0 0 16 16"
      fill="currentColor"
      aria-hidden="true"
      className="h-4 w-4 text-sky-200 transition-colors group-hover:text-white"
    >
      <rect x="1.5" y="1.5" width="5.75" height="5.75" rx="1.2" />
      <rect x="8.75" y="1.5" width="5.75" height="5.75" rx="1.2" />
      <rect x="1.5" y="8.75" width="5.75" height="5.75" rx="1.2" />
      <rect x="8.75" y="8.75" width="5.75" height="5.75" rx="1.2" />
    </svg>
  );
}

function DockMotionButton({
  mouseX,
  tooltip,
  showTooltip,
  ariaLabel,
  className,
  onClick,
  onContextMenu,
  onHoverEnter,
  onHoverLeave,
  children,
  indicator,
}: {
  mouseX: MotionValue<number>;
  tooltip?: string;
  showTooltip?: boolean;
  ariaLabel: string;
  className: string;
  onClick: () => void;
  onContextMenu?: (e: MouseEvent<HTMLButtonElement>) => void;
  onHoverEnter?: (centerX: number) => void;
  onHoverLeave?: () => void;
  children: ReactNode;
  indicator?: ReactNode;
}) {
  const btnRef = useRef<HTMLButtonElement | null>(null);

  const distance = useTransform(mouseX, (val) => {
    if (!Number.isFinite(val) || !btnRef.current) return 200;
    const rect = btnRef.current.getBoundingClientRect();
    return val - (rect.left + rect.width / 2);
  });

  const rawScale = useTransform(distance, [-95, -45, 0, 45, 95], [1, 1.09, 1.22, 1.09, 1]);
  const rawY = useTransform(distance, [-95, -45, 0, 45, 95], [0, -2.5, -6.5, -2.5, 0]);
  const scale = useSpring(rawScale, DOCK_MAGNIFY_SPRING);
  const y = useSpring(rawY, DOCK_MAGNIFY_SPRING);

  return (
    <div className="relative flex flex-col items-center">
      <AnimatePresence>
        {showTooltip && tooltip && (
          <motion.div
            initial={{ opacity: 0, y: 4, scale: 0.94 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 2, scale: 0.95 }}
            transition={DOCK_ICON_SPRING_TRANSITION}
            style={{ willChange: "transform, opacity" }}
            className="pointer-events-none absolute bottom-full z-30 mb-3 max-w-[210px] truncate whitespace-nowrap rounded-lg border border-white/14 bg-[#0b0b0e] px-2.5 py-1 text-[10px] font-medium text-white shadow-[0_8px_20px_rgba(0,0,0,0.85)]"
          >
            {tooltip}
          </motion.div>
        )}
      </AnimatePresence>

      <motion.button
        ref={btnRef}
        type="button"
        onClick={onClick}
        onContextMenu={onContextMenu}
        onMouseEnter={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          onHoverEnter?.(rect.left + rect.width / 2);
        }}
        onMouseLeave={onHoverLeave}
        whileTap={{ scale: 0.9 }}
        style={{
          scale,
          y,
          transformOrigin: "bottom center",
          willChange: "transform",
        }}
        aria-label={ariaLabel}
        className={className}
      >
        {children}
      </motion.button>

      {indicator}
    </div>
  );
}

function DockAppButton({
  mouseX,
  item,
  resolvedIcon,
  isPreviewActive,
  onHoverStart,
  onHoverEnd,
  onLeftClick,
  onRightClick,
}: {
  mouseX: MotionValue<number>;
  item: DockDisplayItem;
  resolvedIcon: string | null;
  isPreviewActive: boolean;
  onHoverStart: (
    item: DockDisplayItem,
    clientCenterX: number,
    resolvedIcon: string | null,
  ) => void;
  onHoverEnd: (item: DockDisplayItem) => void;
  onLeftClick: (item: DockDisplayItem) => void;
  onRightClick: (item: DockDisplayItem, e: MouseEvent<HTMLButtonElement>) => void;
}) {
  const [hovered, setHovered] = useState(false);
  const iconSrc = item.iconBase64 ?? resolvedIcon;
  const showCompactTooltip = hovered && !item.isRunning;

  return (
    <DockMotionButton
      mouseX={mouseX}
      tooltip={item.name}
      showTooltip={showCompactTooltip}
      ariaLabel={item.name}
      onClick={() => onLeftClick(item)}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        onRightClick(item, e);
      }}
      onHoverEnter={(centerX) => {
        setHovered(true);
        onHoverStart(item, centerX, resolvedIcon);
      }}
      onHoverLeave={() => {
        setHovered(false);
        onHoverEnd(item);
      }}
      className={`relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl border transition-colors ${
        item.isFocused
          ? "border-white/30 bg-[#1d1d24] shadow-[0_0_12px_rgba(255,255,255,0.12)]"
          : item.isRunning
            ? isPreviewActive
              ? "border-white/24 bg-[#1b1b22]"
              : "border-white/12 bg-[#141418] hover:border-white/24 hover:bg-[#1b1b22]"
            : "border-transparent bg-[#111114] hover:border-white/16 hover:bg-[#18181d]"
      }`}
      indicator={
        <span
          style={{ willChange: "transform, opacity" }}
          className={`mt-0.5 h-1 w-3 origin-center rounded-full transition-[transform,opacity] duration-200 ${
            item.isFocused
              ? "scale-x-100 bg-sky-300 opacity-100 shadow-[0_0_6px_rgba(125,211,252,0.85)]"
              : item.isRunning
                ? "scale-x-[0.35] bg-white/70 opacity-100"
                : "scale-x-0 bg-transparent opacity-0"
          }`}
        />
      }
    >
      {iconSrc ? (
        <img
          src={iconSrc}
          alt={item.name}
          draggable={false}
          className={`h-5 w-5 object-contain transition-opacity ${
            item.isMinimized ? "opacity-60" : "opacity-100"
          }`}
        />
      ) : (
        <AppWindow className="h-4.5 w-4.5 text-white/80" />
      )}
    </DockMotionButton>
  );
}

export function CenterDock({
  pinnedApps,
  runningApps,
  importedIcons,
  activePreviewKey,
  onIconHoverStart,
  onIconHoverEnd,
  onIconAction,
  onContextMenuOpen,
}: CenterDockProps) {
  const [pinnedIcons, setPinnedIcons] = useState<Record<string, string | null>>({});
  const [launcherHovered, setLauncherHovered] = useState(false);
  const mouseX = useMotionValue<number>(Number.POSITIVE_INFINITY);

  useEffect(() => {
    let active = true;
    for (const pin of pinnedApps) {
      if (pin.iconBase64 || importedIcons[pin.launchPath] || pin.launchPath in pinnedIcons) {
        continue;
      }
      void invoke<string | null>("get_app_icon", { path: pin.launchPath })
        .then((icon) => {
          if (active) {
            setPinnedIcons((prev) => ({ ...prev, [pin.launchPath]: icon }));
          }
        })
        .catch(() => {
          if (active) {
            setPinnedIcons((prev) => ({ ...prev, [pin.launchPath]: null }));
          }
        });
    }
    return () => {
      active = false;
    };
  }, [pinnedApps, pinnedIcons, importedIcons]);

  const { pinnedItems, runningUnpinnedItems } = buildDockItems(pinnedApps, runningApps);

  const handleLeftClick = (item: DockDisplayItem) => {
    onIconAction();
    if (item.isRunning && item.hwnd !== null) {
      void invoke("focus_or_toggle_window", { hwnd: item.hwnd }).catch(() => {});
    } else {
      void invoke("launch_app", {
        path: item.launchPath,
        args: item.args ?? null,
      }).catch(() => {});
    }
  };

  const handleRightClick = (item: DockDisplayItem, e: MouseEvent<HTMLButtonElement>) => {
    onIconAction();
    onContextMenuOpen(item, e.clientX, e.clientY);
  };

  const handleToggleLauncher = () => {
    onIconAction();
    void invoke("toggle_search_overlay").catch(() => {});
  };

  return (
    <GlassSurface
      onMouseMove={(e) => mouseX.set(e.clientX)}
      onMouseLeave={() => mouseX.set(Number.POSITIVE_INFINITY)}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        onIconAction();
        onContextMenuOpen(null, e.clientX, e.clientY);
      }}
      className="flex h-12 items-center gap-2 rounded-2xl px-2.5 pt-1"
    >
      {/* Leftmost Windows / Search Launcher Trigger */}
      <DockMotionButton
        mouseX={mouseX}
        tooltip="Search Launcher"
        showTooltip={launcherHovered}
        ariaLabel="Open Search Launcher"
        onClick={handleToggleLauncher}
        onHoverEnter={() => {
          setLauncherHovered(true);
          onIconAction();
        }}
        onHoverLeave={() => setLauncherHovered(false)}
        className="group relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl border border-white/10 bg-[#121318] transition-colors hover:border-sky-400/35 hover:bg-[#191c25]"
        indicator={<span className="mt-0.5 h-1 w-3 opacity-0" />}
      >
        <WindowsLauncherGlyph />
      </DockMotionButton>

      {(pinnedItems.length > 0 || runningUnpinnedItems.length > 0) && (
        <span
          aria-hidden="true"
          className="mb-1 h-6 w-px shrink-0 bg-[rgba(255,255,255,0.12)]"
        />
      )}

      {pinnedItems.map((item) => (
        <DockAppButton
          key={item.key}
          mouseX={mouseX}
          item={item}
          resolvedIcon={importedIcons[item.launchPath] ?? pinnedIcons[item.launchPath] ?? null}
          isPreviewActive={activePreviewKey === item.key}
          onHoverStart={onIconHoverStart}
          onHoverEnd={onIconHoverEnd}
          onLeftClick={handleLeftClick}
          onRightClick={handleRightClick}
        />
      ))}

      {pinnedItems.length > 0 && runningUnpinnedItems.length > 0 && (
        <span className="mb-1 h-6 w-px shrink-0 bg-[rgba(255,255,255,0.12)]" />
      )}

      {runningUnpinnedItems.map((item) => (
        <DockAppButton
          key={item.key}
          mouseX={mouseX}
          item={item}
          resolvedIcon={null}
          isPreviewActive={activePreviewKey === item.key}
          onHoverStart={onIconHoverStart}
          onHoverEnd={onIconHoverEnd}
          onLeftClick={handleLeftClick}
          onRightClick={handleRightClick}
        />
      ))}

      {pinnedItems.length === 0 && runningUnpinnedItems.length === 0 && (
        <span className="px-2 text-[11px] text-white/55">No open apps</span>
      )}
    </GlassSurface>
  );
}
