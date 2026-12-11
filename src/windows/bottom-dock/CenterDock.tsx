import { useEffect, useState, type MouseEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { AppWindow } from "lucide-react";
import { GLASS_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import type { PinnedAppConfig, RunningApp } from "@/types/ipc";
import { buildDockItems, type DockDisplayItem } from "./dockHelpers";

interface CenterDockProps {
  pinnedApps: PinnedAppConfig[];
  runningApps: RunningApp[];
  onContextMenuOpen: (item: DockDisplayItem, clientX: number, clientY: number) => void;
}

function DockAppButton({
  item,
  resolvedIcon,
  onLeftClick,
  onRightClick,
}: {
  item: DockDisplayItem;
  resolvedIcon: string | null;
  onLeftClick: (item: DockDisplayItem) => void;
  onRightClick: (item: DockDisplayItem, e: MouseEvent<HTMLButtonElement>) => void;
}) {
  const [hovered, setHovered] = useState(false);
  const iconSrc = item.iconBase64 ?? resolvedIcon;

  return (
    <div className="relative flex flex-col items-center">
      {hovered && (
        <div className="pointer-events-none absolute -top-8 z-20 max-w-[180px] truncate rounded-lg border border-white/14 bg-slate-950/90 px-2 py-0.5 text-[10px] font-medium text-white shadow-lg">
          {item.name}
        </div>
      )}

      <motion.button
        type="button"
        onClick={() => onLeftClick(item)}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          onRightClick(item, e);
        }}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
        whileHover={{ y: -3, scale: 1.09 }}
        whileTap={{ scale: 0.93 }}
        transition={GLASS_SPRING_TRANSITION}
        aria-label={item.name}
        className={`relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl border transition ${
          item.isFocused
            ? "border-white/35 bg-white/18 shadow-[0_0_12px_rgba(255,255,255,0.16)]"
            : item.isRunning
              ? "border-white/14 bg-white/[0.08] hover:border-white/28 hover:bg-white/14"
              : "border-transparent bg-white/[0.04] hover:border-white/18 hover:bg-white/10"
        }`}
      >
        {iconSrc ? (
          <img
            src={iconSrc}
            alt={item.name}
            draggable={false}
            className={`h-5 w-5 object-contain transition ${
              item.isMinimized ? "opacity-65" : "opacity-100"
            }`}
          />
        ) : (
          <AppWindow className="h-4.5 w-4.5 text-white/80" />
        )}
      </motion.button>

      <span
        className={`mt-0.5 h-1 rounded-full transition-all ${
          item.isFocused
            ? "w-3 bg-sky-300 shadow-[0_0_6px_rgba(125,211,252,0.85)]"
            : item.isRunning
              ? "w-1 bg-white/65"
              : "w-0 bg-transparent"
        }`}
      />
    </div>
  );
}

export function CenterDock({
  pinnedApps,
  runningApps,
  onContextMenuOpen,
}: CenterDockProps) {
  const [pinnedIcons, setPinnedIcons] = useState<Record<string, string | null>>({});

  useEffect(() => {
    let active = true;
    for (const pin of pinnedApps) {
      if (pin.launchPath in pinnedIcons) continue;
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
  }, [pinnedApps, pinnedIcons]);

  const { pinnedItems, runningUnpinnedItems } = buildDockItems(pinnedApps, runningApps);

  const handleLeftClick = (item: DockDisplayItem) => {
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
    onContextMenuOpen(item, e.clientX, e.clientY);
  };

  return (
    <GlassSurface className="flex h-12 items-center gap-1.5 rounded-2xl px-2.5 pt-1">
      {pinnedItems.map((item) => (
        <DockAppButton
          key={item.key}
          item={item}
          resolvedIcon={pinnedIcons[item.launchPath] ?? null}
          onLeftClick={handleLeftClick}
          onRightClick={handleRightClick}
        />
      ))}

      {pinnedItems.length > 0 && runningUnpinnedItems.length > 0 && (
        <span className="mx-1 mb-1 h-6 w-px bg-white/15" />
      )}

      {runningUnpinnedItems.map((item) => (
        <DockAppButton
          key={item.key}
          item={item}
          resolvedIcon={null}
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
