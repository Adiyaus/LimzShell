export interface DiagnosticErrorEntry {
  tsIso: string;
  scope: string;
  message: string;
}

const MAX_DIAGNOSTIC_ERRORS = 50;
const MAX_MESSAGE_LENGTH = 300;
const errorRingBuffer: DiagnosticErrorEntry[] = [];

function formatDiagnosticError(err: unknown): string {
  if (typeof err === "string") {
    return err.trim().slice(0, MAX_MESSAGE_LENGTH) || "Unknown error";
  }
  if (err instanceof Error) {
    return (err.message || err.name).trim().slice(0, MAX_MESSAGE_LENGTH);
  }
  try {
    return JSON.stringify(err).slice(0, MAX_MESSAGE_LENGTH);
  } catch {
    return String(err).slice(0, MAX_MESSAGE_LENGTH);
  }
}

export function recordDiagnosticError(scope: string, err: unknown): void {
  if (errorRingBuffer.length >= MAX_DIAGNOSTIC_ERRORS) {
    errorRingBuffer.shift();
  }
  errorRingBuffer.push({
    tsIso: new Date().toISOString(),
    scope: scope.trim() || "frontend",
    message: formatDiagnosticError(err),
  });
}

export function getDiagnosticErrors(): DiagnosticErrorEntry[] {
  return errorRingBuffer.slice();
}

export function clearDiagnosticErrors(): void {
  errorRingBuffer.length = 0;
}

export function formatCombinedDiagnostics(
  backendReport: string,
  errors: readonly DiagnosticErrorEntry[] = errorRingBuffer,
): string {
  const base = backendReport.trimEnd();
  if (errors.length === 0) {
    return `${base}\n\n## Frontend Recent Errors (0)\nnone\n`;
  }
  const lines = errors.map(
    (entry) => `[${entry.tsIso}] [${entry.scope}] ${entry.message}`,
  );
  return `${base}\n\n## Frontend Recent Errors (${errors.length})\n${lines.join("\n")}\n`;
}
