import { useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import {
  Check,
  ClipboardList,
  Copy,
  ExternalLink,
  File,
  FileArchive,
  FileImage,
  FileText,
  Film,
  Folder,
  FolderArchive,
  GripVertical,
  Link2,
  Music,
  Pin,
  PinOff,
  Trash2,
  UploadCloud,
  X,
} from "lucide-react";
import type { ClipboardItem, StashItem } from "@/types/ipc";
import { formatBytes, formatRelativeClipboardTime } from "./topPillHelpers";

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

const MICRO_SPRING = {
  type: "spring",
  stiffness: 520,
  damping: 26,
  mass: 0.6,
} as const;

function StashFileIcon({ item }: { item: StashItem }) {
  if (item.thumbnailBase64) {
    return (
      <img
        src={item.thumbnailBase64}
        alt={item.name}
        draggable={false}
        className="h-full w-full object-cover"
      />
    );
  }
  if (item.isDir) {
    return <Folder className="h-4 w-4 text-amber-300" />;
  }
  const mime = item.mimeHint ?? "";
  if (mime.startsWith("image/")) {
    return <FileImage className="h-4 w-4 text-sky-300" />;
  }
  if (mime.startsWith("audio/")) {
    return <Music className="h-4 w-4 text-emerald-300" />;
  }
  if (mime.startsWith("video/")) {
    return <Film className="h-4 w-4 text-purple-300" />;
  }
  if (mime === "application/zip") {
    return <FileArchive className="h-4 w-4 text-orange-300" />;
  }
  if (mime.startsWith("text/") || mime === "application/pdf" || mime === "application/json") {
    return <FileText className="h-4 w-4 text-sky-200" />;
  }
  return <File className="h-4 w-4 text-white/65" />;
}

function ClipboardItemThumb({ item }: { item: ClipboardItem }) {
  if (item.kind === "image" && item.thumbnailBase64) {
    return (
      <img
        src={item.thumbnailBase64}
        alt={item.previewText}
        draggable={false}
        className="h-full w-full object-cover"
      />
    );
  }
  if (item.kind === "image") {
    return <FileImage className="h-4 w-4 text-sky-300" />;
  }
  if (item.kind === "files") {
    return <Folder className="h-4 w-4 text-amber-300" />;
  }
  return <FileText className="h-3.5 w-3.5 text-white/70" />;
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
  const [copiedClipId, setCopiedClipId] = useState<string | null>(null);
  const dragOriginRef = useRef<{ path: string; x: number; y: number } | null>(null);
  const copiedTimerRef = useRef<number | null>(null);
  const copiedClipTimerRef = useRef<number | null>(null);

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
      if (copiedClipTimerRef.current !== null) {
        window.clearTimeout(copiedClipTimerRef.current);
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

  const handleCopyClip = async (id: string) => {
    try {
      await onCopyClipboardItem(id);
      setCopiedClipId(id);
      if (copiedClipTimerRef.current !== null) {
        window.clearTimeout(copiedClipTimerRef.current);
      }
      copiedClipTimerRef.current = window.setTimeout(() => setCopiedClipId(null), 1400);
    } catch {
      // Ignore transient clipboard failures
    }
  };

  const hasUnpinnedClipboard = clipboardItems.some((item) => !item.pinned);

  return (
    <div className="flex flex-col gap-2">
      {/* Segmented Switch + Contextual Clear Action */}
      <div className="flex items-center justify-between gap-2">
        <div className="inline-flex items-center rounded-full border border-white/10 bg-[#121215] p-0.5">
          {(
            [
              {
                id: "files",
                label: "Files",
                count: items.length,
                Icon: FolderArchive,
              },
              {
                id: "clipboard",
                label: "Clipboard",
                count: clipboardItems.length,
                Icon: ClipboardList,
              },
            ] as const
          ).map(({ id, label, count, Icon }) => {
            const active = activeSubTab === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => onSubTabChange(id)}
                className={`relative flex cursor-pointer items-center gap-1 rounded-full px-2.5 py-1 text-[10.5px] font-medium transition-colors ${
                  active ? "text-white" : "text-white/50 hover:text-white/80"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="stash-subtab-pill"
                    transition={{ type: "spring", stiffness: 420, damping: 30 }}
                    className="absolute inset-0 rounded-full border border-white/10 bg-[#232329]"
                  />
                )}
                <Icon className="relative z-10 h-3 w-3" />
                <span className="relative z-10">{label}</span>
                {count > 0 && (
                  <span className="relative z-10 rounded-full bg-white/10 px-1.5 text-[9px] text-white/80 tabular-nums">
                    {count}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        {activeSubTab === "files" && items.length > 0 && (
          <motion.button
            type="button"
            onClick={onClearAll}
            whileHover={{ scale: 1.04 }}
            whileTap={{ scale: 0.94 }}
            transition={MICRO_SPRING}
            className="flex cursor-pointer items-center gap-1 rounded-full border border-white/10 bg-[#1A1A1E] px-2 py-1 text-[10px] font-medium text-white/70 hover:border-rose-400/35 hover:bg-rose-500/15 hover:text-rose-200"
          >
            <Trash2 className="h-2.5 w-2.5" />
            <span>Clear</span>
          </motion.button>
        )}

        {activeSubTab === "clipboard" && clipboardItems.length > 0 && (
          <motion.button
            type="button"
            onClick={onClearClipboardHistory}
            disabled={!hasUnpinnedClipboard}
            whileHover={hasUnpinnedClipboard ? { scale: 1.04 } : undefined}
            whileTap={hasUnpinnedClipboard ? { scale: 0.94 } : undefined}
            transition={MICRO_SPRING}
            title="Clear unpinned clipboard history"
            className="flex cursor-pointer items-center gap-1 rounded-full border border-white/10 bg-[#1A1A1E] px-2 py-1 text-[10px] font-medium text-white/70 hover:border-rose-400/35 hover:bg-rose-500/15 hover:text-rose-200 disabled:cursor-not-allowed disabled:opacity-35"
          >
            <Trash2 className="h-2.5 w-2.5" />
            <span>Clear</span>
          </motion.button>
        )}
      </div>

      {activeSubTab === "files" ? (
        items.length === 0 ? (
          <div className="flex flex-col items-center justify-center rounded-2xl border border-dashed border-white/10 bg-[#121215] px-4 py-4 text-center">
            <UploadCloud className="mb-1 h-4 w-4 text-sky-300/80" />
            <p className="text-[11px] font-medium text-white/85">Drop files onto the Pill</p>
            <p className="mt-0.5 text-[10px] text-white/45">
              Stage files safely, then drag out to any app
            </p>
          </div>
        ) : (
          <div
            data-pill-scrollable="true"
            className="pill-scroll flex max-h-[100px] flex-col gap-1.5 overflow-y-auto pr-0.5"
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
                  className="group flex cursor-grab items-center gap-2 rounded-xl border border-white/10 bg-[#121215] px-2 py-1.5 transition-colors hover:border-white/20 hover:bg-[#19191f] active:cursor-grabbing"
                >
                  <GripVertical className="h-3.5 w-3.5 shrink-0 text-white/25 group-hover:text-white/55" />

                  <div className="flex h-7 w-7 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-white/10 bg-[#1A1A1E]">
                    <StashFileIcon item={item} />
                  </div>

                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[11px] font-medium text-white/92">
                      {item.name}
                    </p>
                    <p className="truncate text-[9.5px] text-white/45 tabular-nums">
                      {item.isDir ? "Folder" : formatBytes(item.sizeBytes)}
                      {item.extension && !item.isDir ? ` • .${item.extension}` : ""}
                    </p>
                  </div>

                  <div
                    className="flex shrink-0 items-center gap-1"
                    onPointerDown={(e) => e.stopPropagation()}
                  >
                    <button
                      type="button"
                      onClick={() => onOpenItem(item.path)}
                      title="Open in OS"
                      aria-label={`Open ${item.name}`}
                      className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg border border-white/10 bg-[#1A1A1E] text-white/70 hover:border-white/20 hover:text-white"
                    >
                      <ExternalLink className="h-3 w-3" />
                    </button>

                    <button
                      type="button"
                      onClick={() => void handleCopyFile(item, "file")}
                      title="Copy File"
                      aria-label={`Copy file ${item.name}`}
                      className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg border border-white/10 bg-[#1A1A1E] text-white/70 hover:border-white/20 hover:text-white"
                    >
                      {copiedFile ? (
                        <Check className="h-3 w-3 text-emerald-300" />
                      ) : (
                        <Copy className="h-3 w-3" />
                      )}
                    </button>

                    <button
                      type="button"
                      onClick={() => void handleCopyFile(item, "path")}
                      title="Copy Path"
                      aria-label={`Copy path ${item.name}`}
                      className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg border border-white/10 bg-[#1A1A1E] text-white/70 hover:border-white/20 hover:text-white"
                    >
                      {copiedPath ? (
                        <Check className="h-3 w-3 text-emerald-300" />
                      ) : (
                        <Link2 className="h-3 w-3" />
                      )}
                    </button>

                    <button
                      type="button"
                      onClick={() => onRemoveItem(item.id)}
                      title="Remove from Stash"
                      aria-label={`Remove ${item.name}`}
                      className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg border border-white/10 bg-[#1A1A1E] text-white/55 hover:border-rose-400/35 hover:bg-rose-500/20 hover:text-rose-200"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )
      ) : clipboardItems.length === 0 ? (
        <div className="flex flex-col items-center justify-center rounded-2xl border border-dashed border-white/10 bg-[#121215] px-4 py-4 text-center">
          <ClipboardList className="mb-1 h-4 w-4 text-white/55" />
          <p className="text-[11px] font-medium text-white/85">Clipboard History Empty</p>
          <p className="mt-0.5 text-[10px] text-white/45">
            Copy text, screenshots, or files anywhere to save here
          </p>
        </div>
      ) : (
        <div
          data-pill-scrollable="true"
          className="pill-scroll flex max-h-[100px] flex-col gap-1.5 overflow-y-auto pr-0.5"
        >
          {clipboardItems.map((item) => {
            const isCopied = copiedClipId === item.id;
            return (
              <div
                key={item.id}
                role="button"
                tabIndex={0}
                onClick={() => void handleCopyClip(item.id)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    void handleCopyClip(item.id);
                  }
                }}
                title="Click to copy back to clipboard"
                className="group flex cursor-pointer items-center gap-2 rounded-xl border border-white/10 bg-[#121215] px-2 py-1.5 text-left transition-colors hover:border-white/20 hover:bg-[#19191f]"
              >
                <div className="flex h-7 w-7 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-white/10 bg-[#1A1A1E]">
                  <ClipboardItemThumb item={item} />
                </div>

                <div className="min-w-0 flex-1">
                  <p className="line-clamp-2 text-[11px] leading-snug font-medium text-white/90">
                    {item.previewText}
                  </p>
                </div>

                <div className="flex shrink-0 items-center gap-1">
                  {isCopied ? (
                    <span className="flex items-center gap-0.5 rounded-full border border-emerald-400/35 bg-emerald-500/20 px-1.5 py-0.5 text-[9.5px] font-semibold text-emerald-300">
                      <Check className="h-2.5 w-2.5" />
                      Copied!
                    </span>
                  ) : (
                    <span className="pr-0.5 text-[9.5px] text-white/40 tabular-nums">
                      {formatRelativeClipboardTime(item.timestamp, nowMs)}
                    </span>
                  )}

                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onTogglePinClipboardItem(item.id);
                    }}
                    title={item.pinned ? "Unpin item" : "Pin item"}
                    aria-label={item.pinned ? "Unpin clipboard item" : "Pin clipboard item"}
                    className={`flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg border transition-colors ${
                      item.pinned
                        ? "border-amber-400/35 bg-amber-500/15 text-amber-300"
                        : "border-white/10 bg-[#1A1A1E] text-white/55 hover:border-white/20 hover:text-white"
                    }`}
                  >
                    {item.pinned ? (
                      <PinOff className="h-3 w-3" />
                    ) : (
                      <Pin className="h-3 w-3" />
                    )}
                  </button>

                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onDeleteClipboardItem(item.id);
                    }}
                    title="Delete item"
                    aria-label="Delete clipboard item"
                    className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg border border-white/10 bg-[#1A1A1E] text-white/55 hover:border-rose-400/35 hover:bg-rose-500/20 hover:text-rose-200"
                  >
                    <X className="h-3 w-3" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
