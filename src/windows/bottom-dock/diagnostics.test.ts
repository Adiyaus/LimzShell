import assert from "node:assert/strict";
import test from "node:test";
import {
  clearDiagnosticErrors,
  formatCombinedDiagnostics,
  getDiagnosticErrors,
  recordDiagnosticError,
} from "../../lib/diagnostics.ts";

test("diagnostic error ring-buffer caps at 50 entries and drops oldest", () => {
  clearDiagnosticErrors();
  for (let i = 0; i < 65; i += 1) {
    recordDiagnosticError(`scope-${i}`, new Error(`err-${i}`));
  }

  const entries = getDiagnosticErrors();
  assert.equal(entries.length, 50);
  assert.equal(entries[0]?.scope, "scope-15");
  assert.equal(entries[0]?.message, "err-15");
  assert.equal(entries[49]?.scope, "scope-64");
  assert.equal(entries[49]?.message, "err-64");
});

test("formatCombinedDiagnostics appends frontend errors cleanly", () => {
  clearDiagnosticErrors();
  recordDiagnosticError("search.launch", "Allowlist rejected");
  const combined = formatCombinedDiagnostics("# LimzShell Diagnostics\nversion=1.2.3");
  assert.match(combined, /version=1\.2\.3/);
  assert.match(combined, /## Frontend Recent Errors \(1\)/);
  assert.match(combined, /\[search\.launch\] Allowlist rejected/);
  clearDiagnosticErrors();
});
