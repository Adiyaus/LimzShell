import { AnimatePresence, motion } from "framer-motion";
import {
  IconBell,
  IconBellOff,
  IconMoon,
  IconTrash,
  IconX,
} from "@/components/icons/ShellIcons";
import type { NotificationsState } from "@/types/ipc";
import { formatNotificationRelativeTime } from "../../bottom-dock/dockHelpers";

interface NotificationsViewProps {
  state: NotificationsState;
  nowMs: number;
  onToggleDnd: () => void;
  onDismiss: (id: string) => void;
  onClearAll: () => void;
}

export function NotificationsView({
  state,
  nowMs,
  onToggleDnd,
  onDismiss,
  onClearAll,
}: NotificationsViewProps) {
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between gap-2">
        <div className="section-label flex items-center gap-1.5">
          {state.dndEnabled ? (
            <IconBellOff active className="h-4 w-4 text-[var(--semantic-amber)]" />
          ) : (
            <IconBell className="h-4 w-4 text-[var(--shell-text-secondary)]" />
          )}
          <span className="tabular-nums">
            {state.dndEnabled
              ? state.items.length > 0
                ? `DND · ${state.items.length}`
                : "Do Not Disturb"
              : state.items.length > 0
                ? `${state.items.length} recent`
                : "Inbox"}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onToggleDnd}
            title={state.dndEnabled ? "Disable Do Not Disturb" : "Enable Do Not Disturb"}
            aria-label="Toggle Do Not Disturb"
            aria-pressed={state.dndEnabled}
            className={`ui-transition flex h-7 cursor-pointer items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-2.5 text-[12.5px] font-medium ${
              state.dndEnabled
                ? "surface-selected text-[var(--shell-text-primary)]"
                : "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            }`}
          >
            <IconMoon
              active={state.dndEnabled}
              className={`h-3.5 w-3.5 ${state.dndEnabled ? "text-[var(--accent-primary)]" : ""}`}
            />
            <span>DND</span>
          </motion.button>

          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onClearAll}
            disabled={state.items.length === 0}
            title="Clear all notifications"
            aria-label="Clear all notifications"
            className="ui-transition flex h-7 items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-2.5 text-[12.5px] font-medium text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--semantic-crimson)] disabled:opacity-35"
          >
            <IconTrash className="h-3.5 w-3.5" />
            <span>Clear</span>
          </motion.button>
        </div>
      </div>

      {state.items.length === 0 ? (
        <div className="flex flex-col items-center justify-center border-t border-[var(--shell-divider)] py-4 text-center">
          {state.dndEnabled ? (
            <IconMoon active glowColor="var(--semantic-amber-border)" className="mb-2 h-5 w-5 text-[var(--semantic-amber)]" />
          ) : (
            <IconBell className="mb-2 h-5 w-5 text-[var(--shell-text-secondary)]" />
          )}
          <p className="text-[14px] font-medium text-[var(--shell-text-primary)]">
            No notifications
          </p>
          {state.dndEnabled && (
            <p className="mt-0.5 text-[13px] text-[var(--shell-text-secondary)]">
              Popups silenced while Do Not Disturb is active
            </p>
          )}
        </div>
      ) : (
        <div
          data-pill-scrollable="true"
          className="pill-scroll flex max-h-[126px] flex-col divide-y divide-[var(--shell-divider)] overflow-y-auto border-t border-[var(--shell-divider)] pr-0.5"
        >
          <AnimatePresence mode="popLayout" initial={false}>
            {state.items.map((item) => (
              <motion.div
                key={item.id}
                layout
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, x: 16 }}
                transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
                className={`group ui-transition row-hover-selected relative rounded-[var(--shell-radius-sm)] py-2 pr-1.5 pl-3 ${
                  !item.isRead ? "surface-selected" : ""
                }`}
              >
                <span
                  aria-hidden="true"
                  className={`active-indicator-v pointer-events-none absolute top-2 bottom-2 left-0.5 transition-opacity duration-150 ${
                    !item.isRead
                      ? "opacity-100"
                      : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
                  }`}
                />

                <div className="mb-0.5 flex items-center justify-between gap-2">
                  <span className="truncate text-[12px] font-medium text-[var(--shell-text-secondary)]">
                    {item.appName}
                  </span>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <span className="text-[11.5px] text-[var(--shell-text-secondary)] tabular-nums">
                      {formatNotificationRelativeTime(item.timestampMs, nowMs)}
                    </span>
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={() => onDismiss(item.id)}
                      aria-label={`Dismiss ${item.title || item.appName}`}
                      title="Dismiss"
                      className="ui-transition flex h-6 w-6 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 hover:bg-[var(--shell-active-bg)] hover:text-[var(--shell-text-primary)] focus-visible:opacity-100"
                    >
                      <IconX className="h-3.5 w-3.5" />
                    </motion.button>
                  </div>
                </div>

                {item.title && (
                  <p className="truncate text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
                    {item.title}
                  </p>
                )}
                {item.body && (
                  <p className="mt-0.5 line-clamp-2 text-[13px] leading-snug text-[var(--shell-text-body)]">
                    {item.body}
                  </p>
                )}
              </motion.div>
            ))}
          </AnimatePresence>
        </div>
      )}
    </div>
  );
}
