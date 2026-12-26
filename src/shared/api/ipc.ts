import { invoke, type InvokeArgs } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { recordDiagnosticError } from "@/lib/diagnostics";

/** Typed wrapper around Tauri `invoke` that logs failures into the diagnostics ring buffer. */
export function invokeLogged<T>(
  command: string,
  diagnosticScope: string,
  args?: InvokeArgs,
): Promise<T | null> {
  return invoke<T>(command, args).catch((err) => {
    recordDiagnosticError(diagnosticScope, err);
    return null;
  });
}

/** Registers a Tauri event listener bound to an `active` lifecycle flag and collects its unlisten handle. */
export function registerLoggedListener<T>(
  eventName: string,
  diagnosticScope: string,
  isActive: () => boolean,
  unlisteners: Array<() => void>,
  handler: (payload: T) => void,
): void {
  void listen<T>(eventName, (event) => {
    if (isActive()) {
      handler(event.payload);
    }
  })
    .then((unlisten) => {
      if (isActive()) {
        unlisteners.push(unlisten);
      } else {
        unlisten();
      }
    })
    .catch((err) => recordDiagnosticError(diagnosticScope, err));
}
