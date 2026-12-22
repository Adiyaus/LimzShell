import { Component, type ErrorInfo, type ReactNode, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { recordDiagnosticError } from "@/lib/diagnostics";

export type ShellErrorBoundaryVariant = "island" | "panel" | "inline";

export interface ShellErrorBoundaryProps {
  surfaceName: string;
  variant?: ShellErrorBoundaryVariant;
  fallbackRef?: RefObject<HTMLDivElement | null>;
  onErrorStateChange?: () => void;
  children: ReactNode;
}

interface ShellErrorBoundaryState {
  hasError: boolean;
  restoringTaskbar: boolean;
}

export class ShellErrorBoundary extends Component<
  ShellErrorBoundaryProps,
  ShellErrorBoundaryState
> {
  public override state: ShellErrorBoundaryState = {
    hasError: false,
    restoringTaskbar: false,
  };

  public static getDerivedStateFromError(): Pick<ShellErrorBoundaryState, "hasError"> {
    return { hasError: true };
  }

  public override componentDidCatch(error: Error, info: ErrorInfo): void {
    const scope = `ui.error_boundary.${this.props.surfaceName
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "_")
      .replace(/^_|_$/g, "")}`;
    const stackFirstLine = info.componentStack
      ?.split("\n")
      .map((line) => line.trim())
      .find((line) => line.length > 0);
    const detail = stackFirstLine ? `${error.message || error.name} (${stackFirstLine})` : error;
    recordDiagnosticError(scope, detail);
    this.props.onErrorStateChange?.();
  }

  private readonly handleReload = (): void => {
    this.setState({ hasError: false, restoringTaskbar: false }, () => {
      this.props.onErrorStateChange?.();
    });
  };

  private readonly handleRestoreTaskbar = (): void => {
    if (this.state.restoringTaskbar) return;
    this.setState({ restoringTaskbar: true });
    void invoke("emergency_restore_taskbar")
      .catch((err: unknown) => {
        recordDiagnosticError("ui.error_boundary.restore_taskbar", err);
      })
      .finally(() => {
        this.setState({ restoringTaskbar: false });
      });
  };

  public override render(): ReactNode {
    if (!this.state.hasError) {
      return this.props.children;
    }

    const { surfaceName, variant = "island", fallbackRef } = this.props;
    const { restoringTaskbar } = this.state;

    if (variant === "inline") {
      return (
        <div
          ref={fallbackRef}
          role="alert"
          className="flex h-[30px] max-w-[440px] items-center gap-2 px-1 text-[12px] text-[var(--shell-text-primary)]"
        >
          <span
            aria-hidden="true"
            className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--semantic-crimson)]"
          />
          <span className="truncate font-medium">{surfaceName} error</span>
          <button
            type="button"
            onClick={this.handleReload}
            className="tactile-press ui-transition shrink-0 rounded-[var(--shell-radius-inner)] border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--shell-text-primary)] hover:brightness-110"
          >
            Reload
          </button>
          <button
            type="button"
            disabled={restoringTaskbar}
            onClick={this.handleRestoreTaskbar}
            className="oled-interactive shrink-0 rounded-[var(--shell-radius-inner)] px-2 py-0.5 text-[11px] font-medium text-[var(--shell-text-body)] hover:text-[var(--shell-text-primary)] disabled:opacity-50"
          >
            Restore Taskbar
          </button>
        </div>
      );
    }

    const containerClass =
      variant === "island"
        ? "glass-surface glass-border flex min-h-[56px] max-w-[340px] items-center justify-between gap-2.5 rounded-[var(--shell-radius-panel)] px-3 py-2 text-[var(--shell-text-primary)]"
        : "flex w-full items-center justify-between gap-2.5 rounded-[var(--shell-radius-control)] px-2.5 py-2.5 text-[var(--shell-text-primary)]";

    return (
      <div
        ref={fallbackRef}
        role="alert"
        onClick={(e) => e.stopPropagation()}
        className={containerClass}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span
            aria-hidden="true"
            className="h-2 w-2 shrink-0 rounded-full bg-[var(--semantic-crimson)]"
          />
          <div className="min-w-0">
            <div className="truncate text-[12.5px] font-medium text-[var(--shell-text-primary)]">
              {surfaceName} unavailable
            </div>
            <div className="truncate text-[11px] text-[var(--shell-text-secondary)]">
              Error logged to diagnostics
            </div>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={this.handleReload}
            className="tactile-press ui-transition rounded-[var(--shell-radius-inner)] border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--shell-text-primary)] hover:brightness-110"
          >
            Reload
          </button>
          <button
            type="button"
            disabled={restoringTaskbar}
            onClick={this.handleRestoreTaskbar}
            className="oled-interactive rounded-[var(--shell-radius-inner)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--shell-text-body)] hover:text-[var(--shell-text-primary)] disabled:opacity-50"
          >
            Restore Taskbar
          </button>
        </div>
      </div>
    );
  }
}
