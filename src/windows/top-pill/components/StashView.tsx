import { useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import {
  IconCheck,
  IconClipboard,
  IconCopy,
  IconExternalLink,
  IconFile,
  IconFileArchive,
  IconFileImage,
  IconFileText,
  IconFilm,
  IconFolder,
  IconFolderArchive,
  IconGrip,
  IconLink,
  IconMusicNote,
  IconTrash,
  IconUploadCloud,
  IconX,
} from "@/components/icons/ShellIcons";
import type { ClipboardItem, StashItem } from "@/types/ipc";
import { formatBytes } from "../topPillHelpers";
import { StashClipboardTab } from "./StashClipboardTab";

export type StashSubTab = "files" | "clipboard";

interface StashViewProps {
  activeSubTab: StashSubTab;
  onSubTabChange: (sub: StashSubTab) => void;
  items: StashItem[];
  clipboardItems: ClipboardItem[];
  nowMs: number;
  onOpenItem: (path: string) => void;
  onCopyItem: (path: string, mode: "file" | "path") => Promise<void>;
  onRemoveItem: (id: string) => void;
  onClearAll: () => void;
  onStartDragOut: (path: string) => void;
  onCopyClipboardItem: (id: string) => Promise<void>;
  onTogglePinClipboardItem: (id: string) => void;
  onDeleteClipboardItem: (id: string) => void;
  onClearClipboardHistory: () => void;
}

function StashFileIcon({ item }: { item: StashItem }) {
  if (item.thumbnailBase64) {
    return (
      <img
        src={item.thumbnailBase64}
        alt={item.name}
        width={26}
        height={26}
        draggable={false}
        className="h-6.5 w-6.5 rounded-[7px] object-cover"
      />
    );
  }
  if (item.isDir) {
    return <IconFolder className="h-[19px] w-[19px] text-[#FBBF24]" />;
  }
  const mime = item.mimeHint ?? "";
  if (mime.startsWith("image/")) {
    return <IconFileImage className="h-[19px] w-[19px] text-[#949BA8]" />;
  }
  if (mime.startsWith("audio/")) {
    return <IconMusicNote className="h-[19px] w-[19px] text-[#949BA8]" />;
  }
  if (mime.startsWith("video/")) {
    return <IconFilm className="h-[19px] w-[19px] text-[#949BA8]" />;
  }
  if (mime === "application/zip") {
    return <IconFileArchive className="h-[19px] w-[19px] text-[#949BA8]" />;
  }
  if (mime.startsWith("text/") || mime === "application/pdf" || mime === "application/json") {
    return <IconFileText className="h-[19px] w-[19px] text-[#949BA8]" />;
  }
  return <IconFile className="h-[19px] w-[19px] text-[#949BA8]" />;
}

export function StashView({
  activeSubTab,
  onSubTabChange,
  items,
  clipboardItems,
  nowMs,
  onOpenItem,
  onCopyItem,
  onRemoveItem,
  onClearAll,
  onStartDragOut,
  onCopyClipboardItem,
  onTogglePinClipboardItem,
  onDeleteClipboardItem,
  onClearClipboardHistory,
}: StashViewProps) {
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const dragOriginRef = useRef<{ path: string; x: number; y: number } | null>(null);
  const copiedTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const handlePointerMove = (event: PointerEvent) => {
      const origin = dragOriginRef.current;
      if (!origin) return;
      const dx = event.clientX - origin.x;
      const dy = event.clientY - origin.y;
      if (dx * dx + dy * dy >= 36) {
        dragOriginRef.current = null;
        onStartDragOut(origin.path);
      }
    };

    const handlePointerUp = () => {
      dragOriginRef.current = null;
    };

    window.addEventListener("pointermove", handlePointerMove);
    window.addEventListener("pointerup", handlePointerUp);
    window.addEventListener("pointercancel", handlePointerUp);
    return () => {
      window.removeEventListener("pointermove", handlePointerMove);
      window.removeEventListener("pointerup", handlePointerUp);
      window.removeEventListener("pointercancel", handlePointerUp);
      if (copiedTimerRef.current !== null) {
        window.clearTimeout(copiedTimerRef.current);
      }
    };
  }, [onStartDragOut]);

  const handleCopyFile = async (item: StashItem, mode: "file" | "path") => {
    try {
      await onCopyItem(item.path, mode);
      setCopiedKey(`${item.id}:${mode}`);
      if (copiedTimerRef.current !== null) {
        window.clearTimeout(copiedTimerRef.current);
      }
      copiedTimerRef.current = window.setTimeout(() => setCopiedKey(null), 1300);
    } catch {
      // Ignore transient clipboard failures
    }
  };

  const hasUnpinnedClipboard = clipboardItems.some((item) => !item.pinned);

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between gap-2 border-b border-white/[0.065] pb-1.5">
        <div role="tablist" aria-label="Stash views" className="inline-flex items-center gap-3.5">
          {(
            [
              {
                id: "files",
                label: "Files",
                count: items.length,
                Icon: IconFolderArchive,
              },
              {
                id: "clipboard",
                label: "Clipboard",
                count: clipboardItems.length,
                Icon: IconClipboard,
              },
            ] as const
          ).map(({ id, label, count, Icon }) => {
            const active = activeSubTab === id;
            return (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => onSubTabChange(id)}
                className={`ui-transition relative flex h-7 items-center gap-1.5 px-1 text-[13px] font-medium ${
                  active ? "text-[#F8FAFC]" : "text-[#949BA8] hover:text-[#CBD5E1]"
                }`}
              >
                <Icon active={active} className="h-[16px] w-[16px]" />
                <span>{label}</span>
                {count > 0 && (
                  <span className="text-[11.5px] text-[#949BA8] tabular-nums">
                    {count}
                  </span>
                )}
                {active && (
                  <motion.span
                    layoutId="stash-subtab-pill"
                    transition={{ type: "spring", stiffness: 420, damping: 32 }}
                    className="active-indicator-h absolute inset-x-0 -bottom-[7px]"
                  />
                )}
              </button>
            );
          })}
        </div>

        {activeSubTab === "files" && items.length > 0 && (
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onClearAll}
            title="Clear all stashed files"
            className="ui-transition flex h-7 items-center gap-1.5 rounded-[8px] px-2.5 text-[12.5px] font-medium text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F87171]"
          >
            <IconTrash className="h-3.5 w-3.5" />
            <span>Clear</span>
          </motion.button>
        )}

        {activeSubTab === "clipboard" && clipboardItems.length > 0 && (
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onClearClipboardHistory}
            disabled={!hasUnpinnedClipboard}
            title="Clear unpinned clipboard history"
            className="ui-transition flex h-7 items-center gap-1.5 rounded-[8px] px-2.5 text-[12.5px] font-medium text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F87171] disabled:opacity-35"
          >
            <IconTrash className="h-3.5 w-3.5" />
            <span>Clear</span>
          </motion.button>
        )}
      </div>

      {activeSubTab === "files" ? (
        items.length === 0 ? (
          <div className="flex flex-col items-center justify-center py-4 text-center">
            <IconUploadCloud className="mb-2 h-5 w-5 text-[#949BA8]" />
            <p className="text-[14px] font-medium text-[#F8FAFC]">Drop files onto Top Pill</p>
            <p className="mt-0.5 text-[13px] text-[#949BA8]">
              Drag out staged items to any app
            </p>
          </div>
        ) : (
          <div
            data-pill-scrollable="true"
            className="pill-scroll flex max-h-[122px] flex-col divide-y divide-white/[0.05] overflow-y-auto pr-0.5"
          >
            {items.map((item) => {
              const copiedFile = copiedKey === `${item.id}:file`;
              const copiedPath = copiedKey === `${item.id}:path`;

              return (
                <div
                  key={item.id}
                  draggable={false}
                  onPointerDown={(e) => {
                    if (e.button !== 0) return;
                    dragOriginRef.current = {
                      path: item.path,
                      x: e.clientX,
                      y: e.clientY,
                    };
                  }}
                  title="Drag out to another app"
                  className="group ui-transition row-hover-selected relative flex cursor-grab items-center gap-2 rounded-[10px] py-1.5 pr-1.5 pl-3 active:cursor-grabbing"
                >
                  <span
                    aria-hidden="true"
                    className="active-indicator-v pointer-events-none absolute top-1.5 bottom-1.5 left-0.5 opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-within:opacity-100"
                  />

                  <IconGrip className="h-4 w-4 shrink-0 text-[#646B78] group-hover:text-[#CBD5E1]" />

                  <div className="flex h-6.5 w-6.5 shrink-0 items-center justify-center">
                    <StashFileIcon item={item} />
                  </div>

                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[14px] font-medium tracking-[-0.015em] text-[#F8FAFC]">
                      {item.name}
                    </p>
                    <p className="truncate text-[12px] text-[#949BA8] tabular-nums">
                      {item.isDir ? "Folder" : formatBytes(item.sizeBytes)}
                      {item.extension && !item.isDir ? ` · .${item.extension}` : ""}
                    </p>
                  </div>

                  <div
                    className={`flex shrink-0 items-center gap-1 transition-opacity duration-150 ${
                      copiedFile || copiedPath
                        ? "opacity-100"
                        : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
                    }`}
                    onPointerDown={(e) => e.stopPropagation()}
                  >
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={() => onOpenItem(item.path)}
                      title="Open in OS"
                      aria-label={`Open ${item.name}`}
                      className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.08] hover:text-[#F8FAFC]"
                    >
                      <IconExternalLink className="h-3.5 w-3.5" />
                    </motion.button>

                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={() => void handleCopyFile(item, "file")}
                      title="Copy File"
                      aria-label={`Copy file ${item.name}`}
                      className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.08] hover:text-[#F8FAFC]"
                    >
                      {copiedFile ? (
                        <IconCheck className="h-3.5 w-3.5 text-[#34D399]" />
                      ) : (
                        <IconCopy className="h-3.5 w-3.5" />
                      )}
                    </motion.button>

                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={() => void handleCopyFile(item, "path")}
                      title="Copy Path"
                      aria-label={`Copy path ${item.name}`}
                      className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.08] hover:text-[#F8FAFC]"
                    >
                      {copiedPath ? (
                        <IconCheck className="h-3.5 w-3.5 text-[#34D399]" />
                      ) : (
                        <IconLink className="h-3.5 w-3.5" />
                      )}
                    </motion.button>

                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={() => onRemoveItem(item.id)}
                      title="Remove from Stash"
                      aria-label={`Remove ${item.name}`}
                      className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.08] hover:text-[#F87171]"
                    >
                      <IconX className="h-3.5 w-3.5" />
                    </motion.button>
                  </div>
                </div>
              );
            })}
          </div>
        )
      ) : (
        <StashClipboardTab
          clipboardItems={clipboardItems}
          nowMs={nowMs}
          onCopyClipboardItem={onCopyClipboardItem}
          onTogglePinClipboardItem={onTogglePinClipboardItem}
          onDeleteClipboardItem={onDeleteClipboardItem}
        />
      )}
    </div>
  );
}
