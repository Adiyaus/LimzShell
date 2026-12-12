import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  motion,
  useMotionValue,
  useSpring,
  useTransform,
  type MotionValue,
} from "framer-motion";
import { AppWindow } from "lucide-react";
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
  isSearchOpen?: boolean;
  onIconHoverStart: (
    item: DockDisplayItem,
    clientCenterX: number,
    resolvedIcon: string | null,
  ) => void;
  onIconHoverEnd: (item: DockDisplayItem) => void;
  onIconAction: () => void;
  onTooltipChange: (tooltip: { label: string; clientCenterX: number } | null) => void;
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

  // Kept within 52px idle capsule headroom (34px * 1.18 + 3.5px lift + 8px bottom = 51.6px)
  const rawScale = useTransform(distance, [-95, -45, 0, 45, 95], [1, 1.07, 1.18, 1.07, 1]);
  const rawY = useTransform(distance, [-95, -45, 0, 45, 95], [0, -1.5, -3.5, -1.5, 0]);
  const scale = useSpring(rawScale, DOCK_MAGNIFY_SPRING);
  const y = useSpring(rawY, DOCK_MAGNIFY_SPRING);

  return (
    <div className="relative flex flex-col items-center">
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
  onTooltipChange,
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
  onTooltipChange: (tooltip: { label: string; clientCenterX: number } | null) => void;
  onLeftClick: (item: DockDisplayItem) => void;
  onRightClick: (item: DockDisplayItem, e: MouseEvent<HTMLButtonElement>) => void;
}) {
  const iconSrc = item.iconBase64 ?? resolvedIcon;

  return (
    <DockMotionButton
      mouseX={mouseX}
      ariaLabel={item.name}
      onClick={() => onLeftClick(item)}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        onRightClick(item, e);
      }}
      onHoverEnter={(centerX) => {
        onTooltipChange(item.isRunning ? null : { label: item.name, clientCenterX: centerX });
        onHoverStart(item, centerX, resolvedIcon);
      }}
      onHoverLeave={() => {
        onTooltipChange(null);
        onHoverEnd(item);
      }}
      className={`relative flex h-[34px] w-[34px] cursor-pointer items-center justify-center rounded-xl border transition-colors ${
        item.isFocused
          ? "border-white/30 bg-[#1d1d24] shadow-[0_0_12px_rgba(255,255,255,0.12)]"
          : item.isRunning
            ? isPreviewActive
              ? "border-white/25 bg-[#1b1b22]"
              : "border-white/12 bg-[#141419] hover:border-white/24 hover:bg-[#1b1b22]"
            : "border-transparent bg-[#111115] hover:border-white/16 hover:bg-[#191920]"
      }`}
      indicator={
        <span
          style={{ willChange: "transform, opacity" }}
          className={`mt-0.5 h-[3px] w-3 origin-center rounded-full transition-[transform,opacity] duration-200 ${
            item.isFocused
              ? "scale-x-100 bg-sky-300 opacity-100 shadow-[0_0_6px_rgba(125,211,252,0.85)]"
              : item.isRunning
                ? "scale-x-[0.38] bg-white/70 opacity-100"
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
  isSearchOpen = false,
  onIconHoverStart,
  onIconHoverEnd,
  onIconAction,
  onTooltipChange,
  onContextMenuOpen,
}: CenterDockProps) {
  const [pinnedIcons, setPinnedIcons] = useState<Record<string, string | null>>({});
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
    onTooltipChange(null);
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
    onTooltipChange(null);
    onIconAction();
    onContextMenuOpen(item, e.clientX, e.clientY);
  };

  const handleToggleLauncher = () => {
    onTooltipChange(null);
    onIconAction();
    void invoke("toggle_search_overlay").catch(() => {});
  };

  return (
    <div
      onMouseMove={(e) => mouseX.set(e.clientX)}
      onMouseLeave={() => {
        mouseX.set(Number.POSITIVE_INFINITY);
        onTooltipChange(null);
      }}
      className="flex h-full items-center gap-1.5 px-2.5 pt-1"
    >
      {/* Leftmost Windows / Search Launcher Trigger */}
      <DockMotionButton
        mouseX={mouseX}
        ariaLabel={isSearchOpen ? "Close Search Launcher" : "Open Search Launcher"}
        onClick={handleToggleLauncher}
        onHoverEnter={(centerX) => {
          if (!isSearchOpen) {
            onTooltipChange({ label: "Search Launcher", clientCenterX: centerX });
          }
          onIconAction();
        }}
        onHoverLeave={() => onTooltipChange(null)}
        className={`group relative flex h-[34px] w-[34px] cursor-pointer items-center justify-center rounded-xl border transition-colors ${
          isSearchOpen
            ? "border-sky-400/55 bg-sky-500/20 shadow-[0_0_14px_rgba(56,189,248,0.28)]"
            : "border-white/10 bg-[#121319] hover:border-sky-400/35 hover:bg-[#191c25]"
        }`}
        indicator={
          <span
            style={{ willChange: "transform, opacity" }}
            className={`mt-0.5 h-[3px] w-3 origin-center rounded-full transition-[transform,opacity] duration-200 ${
              isSearchOpen
                ? "scale-x-100 bg-sky-300 opacity-100 shadow-[0_0_6px_rgba(125,211,252,0.85)]"
                : "scale-x-0 bg-transparent opacity-0"
            }`}
          />
        }
      >
        <WindowsLauncherGlyph />
      </DockMotionButton>

      {(pinnedItems.length > 0 || runningUnpinnedItems.length > 0) && (
        <span
          aria-hidden="true"
          className="mb-1 h-5 w-px shrink-0 bg-white/[0.10]"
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
          onTooltipChange={onTooltipChange}
          onLeftClick={handleLeftClick}
          onRightClick={handleRightClick}
        />
      ))}

      {pinnedItems.length > 0 && runningUnpinnedItems.length > 0 && (
        <span className="mb-1 h-5 w-px shrink-0 bg-white/[0.10]" />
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
          onTooltipChange={onTooltipChange}
          onLeftClick={handleLeftClick}
          onRightClick={handleRightClick}
        />
      ))}

      {pinnedItems.length === 0 && runningUnpinnedItems.length === 0 && (
        <span className="px-2 text-[11px] text-[#8E8E93]">No open apps</span>
      )}
    </div>
  );
}
