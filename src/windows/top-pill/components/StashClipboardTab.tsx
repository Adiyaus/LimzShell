import { useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import {
  IconCheck,
  IconClipboard,
  IconFileImage,
  IconFileText,
  IconFolder,
  IconPin,
  IconPinOff,
  IconX,
} from "@/components/icons/ShellIcons";
import type { ClipboardItem } from "@/types/ipc";
import { formatRelativeClipboardTime } from "../topPillHelpers";

function ClipboardItemThumb({ item }: { item: ClipboardItem }) {
  if (item.kind === "image" && item.thumbnailBase64) {
    return (
      <img
        src={item.thumbnailBase64}
        alt={item.previewText}
        width={26}
        height={26}
        draggable={false}
        className="h-6.5 w-6.5 rounded-[7px] object-cover"
      />
    );
  }
  if (item.kind === "image") {
    return <IconFileImage className="h-[19px] w-[19px] text-[var(--shell-text-secondary)]" />;
  }
  if (item.kind === "files") {
    return <IconFolder className="h-[19px] w-[19px] text-[var(--semantic-amber)]" />;
  }
  return <IconFileText className="h-[19px] w-[19px] text-[var(--shell-text-secondary)]" />;
}

interface StashClipboardTabProps {
  clipboardItems: ClipboardItem[];
  nowMs: number;
  onCopyClipboardItem: (id: string) => Promise<void>;
  onTogglePinClipboardItem: (id: string) => void;
  onDeleteClipboardItem: (id: string) => void;
}

export function StashClipboardTab({
  clipboardItems,
  nowMs,
  onCopyClipboardItem,
  onTogglePinClipboardItem,
  onDeleteClipboardItem,
}: StashClipboardTabProps) {
  const [copiedClipId, setCopiedClipId] = useState<string | null>(null);
  const copiedClipTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copiedClipTimerRef.current !== null) {
        window.clearTimeout(copiedClipTimerRef.current);
      }
    };
  }, []);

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

  if (clipboardItems.length === 0) {
    return (
      <div className="flex flex-col items-center justify-center py-4 text-center">
        <IconClipboard className="mb-2 h-5 w-5 text-[var(--shell-text-secondary)]" />
        <p className="text-[14px] font-medium text-[var(--shell-text-primary)]">Clipboard history empty</p>
        <p className="mt-0.5 text-[13px] text-[var(--shell-text-secondary)]">
          Copied text, images, and files appear here
        </p>
      </div>
    );
  }

  return (
    <div
      data-pill-scrollable="true"
      className="pill-scroll flex max-h-[122px] flex-col divide-y divide-[var(--shell-divider)] overflow-y-auto pr-0.5"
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
            title="Click to copy to clipboard"
            className="group ui-transition row-hover-selected relative flex cursor-pointer items-center gap-2.5 rounded-[var(--shell-radius-sm)] py-1.5 pr-1.5 pl-3 text-left"
          >
            <span
              aria-hidden="true"
              className="active-indicator-v pointer-events-none absolute top-1.5 bottom-1.5 left-0.5 opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-visible:opacity-100"
            />

            <div className="flex h-6.5 w-6.5 shrink-0 items-center justify-center">
              <ClipboardItemThumb item={item} />
            </div>

            <div className="min-w-0 flex-1">
              <p className="line-clamp-2 text-[13px] leading-snug font-medium text-[var(--shell-text-body)] group-hover:text-[var(--shell-text-primary)]">
                {item.previewText}
              </p>
            </div>

            <div className="flex shrink-0 items-center gap-1">
              {isCopied ? (
                <span className="flex items-center gap-1 text-[12px] font-semibold text-[var(--semantic-emerald)]">
                  <IconCheck className="h-3.5 w-3.5" />
                  Copied
                </span>
              ) : (
                <span className="pr-0.5 text-[11.5px] text-[var(--shell-text-secondary)] tabular-nums">
                  {formatRelativeClipboardTime(item.timestamp, nowMs)}
                </span>
              )}

              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={(e) => {
                  e.stopPropagation();
                  onTogglePinClipboardItem(item.id);
                }}
                title={item.pinned ? "Unpin item" : "Pin item"}
                aria-label={item.pinned ? "Unpin clipboard item" : "Pin clipboard item"}
                className={`ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] hover:bg-[var(--shell-active-bg)] ${
                  item.pinned
                    ? "text-[var(--semantic-amber)] opacity-100"
                    : "text-[var(--shell-text-secondary)] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 hover:text-[var(--shell-text-primary)] focus-visible:opacity-100"
                }`}
              >
                {item.pinned ? (
                  <IconPinOff className="h-3.5 w-3.5" />
                ) : (
                  <IconPin className="h-3.5 w-3.5" />
                )}
              </motion.button>

              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={(e) => {
                  e.stopPropagation();
                  onDeleteClipboardItem(item.id);
                }}
                title="Delete item"
                aria-label="Delete clipboard item"
                className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 hover:bg-[var(--shell-active-bg)] hover:text-[var(--semantic-crimson)] focus-visible:opacity-100"
              >
                <IconX className="h-3.5 w-3.5" />
              </motion.button>
            </div>
          </div>
        );
      })}
    </div>
  );
}
