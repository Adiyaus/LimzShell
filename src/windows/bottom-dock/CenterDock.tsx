import { useEffect, useState, type MouseEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "framer-motion";
import { AppWindow } from "lucide-react";
import { DOCK_ICON_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import type { PinnedAppConfig, RunningApp } from "@/types/ipc";
import { buildDockItems, type DockDisplayItem } from "./dockHelpers";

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

function DockAppButton({
  item,
  resolvedIcon,
  isPreviewActive,
  onHoverStart,
  onHoverEnd,
  onLeftClick,
  onRightClick,
}: {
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
    <div className="relative flex flex-col items-center">
      <AnimatePresence>
        {showCompactTooltip && (
          <motion.div
            initial={{ opacity: 0, y: 4, scale: 0.94 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 2, scale: 0.95 }}
            transition={DOCK_ICON_SPRING_TRANSITION}
            style={{ willChange: "transform, opacity" }}
            className="pointer-events-none absolute bottom-full z-30 mb-2.5 max-w-[210px] truncate whitespace-nowrap rounded-lg border border-white/14 bg-[#0b0b0e] px-2.5 py-1 text-[10px] font-medium text-white shadow-[0_8px_20px_rgba(0,0,0,0.85)]"
          >
            {item.name}
          </motion.div>
        )}
      </AnimatePresence>

      <motion.button
        type="button"
        onClick={() => onLeftClick(item)}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          onRightClick(item, e);
        }}
        onMouseEnter={(e) => {
          setHovered(true);
          const rect = e.currentTarget.getBoundingClientRect();
          onHoverStart(item, rect.left + rect.width / 2, resolvedIcon);
        }}
        onMouseLeave={() => {
          setHovered(false);
          onHoverEnd(item);
        }}
        whileHover={{ y: -4, scale: 1.1 }}
        whileTap={{ scale: 0.93 }}
        transition={DOCK_ICON_SPRING_TRANSITION}
        style={{ willChange: "transform" }}
        aria-label={item.name}
        className={`relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl border transition-colors ${
          item.isFocused
            ? "border-white/30 bg-[#1d1d24] shadow-[0_0_12px_rgba(255,255,255,0.12)]"
            : item.isRunning
              ? isPreviewActive
                ? "border-white/24 bg-[#1b1b22]"
                : "border-white/12 bg-[#141418] hover:border-white/24 hover:bg-[#1b1b22]"
              : "border-transparent bg-[#111114] hover:border-white/16 hover:bg-[#18181d]"
        }`}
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
      </motion.button>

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
    </div>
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

  return (
    <GlassSurface
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        onIconAction();
        onContextMenuOpen(null, e.clientX, e.clientY);
      }}
      className="flex h-12 items-center gap-1.5 rounded-2xl px-2.5 pt-1"
    >
      {pinnedItems.map((item) => (
        <DockAppButton
          key={item.key}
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
        <span className="mx-1 mb-1 h-6 w-px bg-white/12" />
      )}

      {runningUnpinnedItems.map((item) => (
        <DockAppButton
          key={item.key}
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
