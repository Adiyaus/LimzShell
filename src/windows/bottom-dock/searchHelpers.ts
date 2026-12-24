import type { AppLaunchStat, InstalledApp } from "../../types/ipc.ts";

export interface MathEvalResult {
  expression: string;
  formatted: string;
  value: number;
}

export interface QuickCommandDescriptor {
  id: string;
  commandText: string;
  title: string;
  subtitle: string;
  requiresConfirm: boolean;
  accent: "rose" | "sky" | "amber" | "emerald";
}

export type SearchResultItem =
  | {
      id: string;
      kind: "calculator";
      title: string;
      subtitle: string;
      copyValue: string;
    }
  | {
      id: string;
      kind: "command";
      title: string;
      subtitle: string;
      commandText: string;
      requiresConfirm: boolean;
      accent: QuickCommandDescriptor["accent"];
    }
  | {
      id: string;
      kind: "app";
      title: string;
      subtitle: string;
      app: InstalledApp;
    };

type Token =
  | { type: "num"; value: number }
  | { type: "op"; value: "+" | "-" | "*" | "/" | "^" }
  | { type: "lparen" }
  | { type: "rparen" };

function tokenizeMath(raw: string): Token[] | null {
  const s = raw.replace(/×/g, "*").replace(/÷/g, "/").trim();
  if (!s) return null;

  const tokens: Token[] = [];
  let i = 0;

  while (i < s.length) {
    const ch = s[i];
    if (ch === " " || ch === "\t") {
      i += 1;
      continue;
    }
    if (ch === "(") {
      tokens.push({ type: "lparen" });
      i += 1;
      continue;
    }
    if (ch === ")") {
      tokens.push({ type: "rparen" });
      i += 1;
      continue;
    }
    if (ch === "+" || ch === "-" || ch === "*" || ch === "/" || ch === "^") {
      tokens.push({ type: "op", value: ch });
      i += 1;
      continue;
    }
    if ((ch >= "0" && ch <= "9") || ch === ".") {
      const start = i;
      let dotCount = 0;
      while (i < s.length && ((s[i] >= "0" && s[i] <= "9") || s[i] === ".")) {
        if (s[i] === ".") dotCount += 1;
        if (dotCount > 1) return null;
        i += 1;
      }
      const numStr = s.slice(start, i);
      if (numStr === ".") return null;
      let val = Number(numStr);
      if (!Number.isFinite(val)) return null;
      if (i < s.length && s[i] === "%") {
        val /= 100;
        i += 1;
      }
      tokens.push({ type: "num", value: val });
      continue;
    }
    return null;
  }

  return tokens.length > 0 ? tokens : null;
}

function evaluateTokens(tokens: Token[]): number | null {
  let pos = 0;

  const peek = (): Token | undefined => tokens[pos];
  const consume = (): Token | undefined => tokens[pos++];

  const parseExpr = (): number | null => {
    let left = parseTerm();
    if (left === null) return null;
    while (true) {
      const t = peek();
      if (t?.type === "op" && (t.value === "+" || t.value === "-")) {
        consume();
        const right = parseTerm();
        if (right === null) return null;
        left = t.value === "+" ? left + right : left - right;
      } else {
        break;
      }
    }
    return left;
  };

  const parseTerm = (): number | null => {
    let left = parsePower();
    if (left === null) return null;
    while (true) {
      const t = peek();
      if (t?.type === "op" && (t.value === "*" || t.value === "/")) {
        consume();
        const right = parsePower();
        if (right === null) return null;
        if (t.value === "/") {
          if (right === 0) return null;
          left /= right;
        } else {
          left *= right;
        }
      } else {
        break;
      }
    }
    return left;
  };

  const parsePower = (): number | null => {
    const base = parseUnary();
    if (base === null) return null;
    const t = peek();
    if (t?.type === "op" && t.value === "^") {
      consume();
      const exp = parsePower();
      if (exp === null) return null;
      return Math.pow(base, exp);
    }
    return base;
  };

  const parseUnary = (): number | null => {
    const t = peek();
    if (t?.type === "op" && (t.value === "+" || t.value === "-")) {
      consume();
      const inner = parseUnary();
      if (inner === null) return null;
      return t.value === "-" ? -inner : inner;
    }
    return parsePrimary();
  };

  const parsePrimary = (): number | null => {
    const t = consume();
    if (!t) return null;
    if (t.type === "num") return t.value;
    if (t.type === "lparen") {
      const inner = parseExpr();
      if (inner === null) return null;
      const close = consume();
      if (close?.type !== "rparen") return null;
      return inner;
    }
    return null;
  };

  const result = parseExpr();
  if (result === null || pos !== tokens.length || !Number.isFinite(result)) {
    return null;
  }
  return result;
}

function formatMathValue(value: number): string {
  const normalized = Object.is(value, -0) ? 0 : Number(value.toPrecision(12));
  return String(normalized);
}

/** Evaluates arithmetic and percentage expressions safely via a recursive-descent parser (no `eval`). */
export function evaluateInlineMath(rawQuery: string): MathEvalResult | null {
  const trimmed = rawQuery.trim();
  if (!trimmed) return null;

  // Handle "<pct>% of <expr>" (e.g. "18% of 240").
  const ofMatch = /^(\d+(?:\.\d+)?)\s*%\s+of\s+(.+)$/i.exec(trimmed);
  if (ofMatch) {
    const pct = Number(ofMatch[1]);
    const rhsTokens = tokenizeMath(ofMatch[2]);
    if (!rhsTokens) return null;
    const rhsVal = evaluateTokens(rhsTokens);
    if (rhsVal === null || !Number.isFinite(pct)) return null;
    const val = (pct / 100) * rhsVal;
    if (!Number.isFinite(val)) return null;
    return {
      expression: trimmed,
      value: Number(val.toPrecision(12)),
      formatted: formatMathValue(val),
    };
  }

  // Handle "<expr> +/- <pct>%" (e.g. "200 - 15%", "100 + 18%").
  const relPctMatch = /^(.+?)\s*([+-])\s*(\d+(?:\.\d+)?)\s*%$/.exec(trimmed);
  if (relPctMatch) {
    const lhsTokens = tokenizeMath(relPctMatch[1]);
    const pct = Number(relPctMatch[3]);
    if (lhsTokens && Number.isFinite(pct)) {
      const lhsVal = evaluateTokens(lhsTokens);
      if (lhsVal !== null) {
        const delta = lhsVal * (pct / 100);
        const val = relPctMatch[2] === "+" ? lhsVal + delta : lhsVal - delta;
        if (Number.isFinite(val)) {
          return {
            expression: trimmed,
            value: Number(val.toPrecision(12)),
            formatted: formatMathValue(val),
          };
        }
      }
    }
  }

  // Require an operator or percentage marker so plain numbers or app prefixes don't trigger calc mode.
  if (!/[+\-*/^%×÷]/.test(trimmed)) {
    return null;
  }

  const tokens = tokenizeMath(trimmed);
  if (!tokens) return null;
  const val = evaluateTokens(tokens);
  if (val === null) return null;

  return {
    expression: trimmed,
    value: Number(val.toPrecision(12)),
    formatted: formatMathValue(val),
  };
}

const STATIC_COMMANDS: QuickCommandDescriptor[] = [
  {
    id: "cmd-lock",
    commandText: "lock",
    title: "Lock PC",
    subtitle: "Lock current Windows session",
    requiresConfirm: false,
    accent: "sky",
  },
  {
    id: "cmd-sleep",
    commandText: "sleep",
    title: "Sleep PC",
    subtitle: "Put Windows to sleep",
    requiresConfirm: false,
    accent: "emerald",
  },
  {
    id: "cmd-restart",
    commandText: "restart",
    title: "Restart Windows",
    subtitle: "Requires confirmation before rebooting",
    requiresConfirm: true,
    accent: "amber",
  },
  {
    id: "cmd-shutdown",
    commandText: "shutdown",
    title: "Shut Down Windows",
    subtitle: "Requires confirmation before powering off",
    requiresConfirm: true,
    accent: "rose",
  },
];

export function matchQuickCommand(rawQuery: string): QuickCommandDescriptor | null {
  const lower = rawQuery.trim().toLowerCase();
  if (!lower) return null;

  const pomoMatch = /^(?:pomo|pomodoro|timer)(?:\s+(\d{1,3})m?)?$/.exec(lower);
  if (pomoMatch) {
    const mins = Math.min(180, Math.max(1, Number(pomoMatch[1] ?? "25") || 25));
    return {
      id: `cmd-pomo-${mins}`,
      commandText: `pomo ${mins}`,
      title: `Start Pomodoro (${mins}m)`,
      subtitle: "Starts Focus timer in Top Pill",
      requiresConfirm: false,
      accent: "rose",
    };
  }

  return (
    STATIC_COMMANDS.find(
      (c) =>
        c.commandText === lower ||
        (lower === "reboot" && c.commandText === "restart") ||
        (lower === "poweroff" && c.commandText === "shutdown"),
    ) ?? null
  );
}

function matchPartialCommands(rawQuery: string): QuickCommandDescriptor[] {
  const lower = rawQuery.trim().toLowerCase();
  if (!lower) return [];

  const exact = matchQuickCommand(lower);
  if (exact) return [exact];

  const candidates: QuickCommandDescriptor[] = [
    {
      id: "cmd-pomo-25",
      commandText: "pomo 25",
      title: "Start Pomodoro (25m)",
      subtitle: "Type 'pomo <minutes>' to customize Focus timer",
      requiresConfirm: false,
      accent: "rose",
    },
    ...STATIC_COMMANDS,
  ];

  return candidates.filter(
    (c) =>
      c.commandText.startsWith(lower) ||
      c.title.toLowerCase().includes(lower),
  );
}

const BILINGUAL_ALIAS_GROUPS: readonly (readonly string[])[] = [
  ["kamera", "camera"],
  ["kalkulator", "calculator"],
  ["pengaturan", "settings"],
  ["foto", "photos", "photo"],
  ["catatan", "notepad"],
  ["jam", "clock"],
  ["kalender", "calendar"],
  ["cuaca", "weather"],
  ["toko", "store"],
  ["rekam suara", "perekam suara", "sound recorder", "voice recorder"],
  ["berkas", "penjelajah berkas", "file explorer"],
];

export function expandSearchAliases(rawQuery: string): string[] {
  const q = rawQuery.trim().toLowerCase();
  if (!q) return [];

  const terms: string[] = [q];
  for (const group of BILINGUAL_ALIAS_GROUPS) {
    const matched = group.some(
      (alias) =>
        alias === q ||
        (q.length >= 3 && alias.startsWith(q)) ||
        (alias.length >= 3 && q.includes(alias)),
    );
    if (matched) {
      for (const alias of group) {
        if (!terms.includes(alias)) {
          terms.push(alias);
        }
      }
    }
  }
  return terms;
}

function scoreSingleTerm(
  term: string,
  app: InstalledApp,
  allowSubsequence: boolean,
): number {
  const nameLower = app.name.toLowerCase();
  if (nameLower === term) return 100;
  if (nameLower.startsWith(term)) return 88;

  const words = nameLower.split(/[\s\-_.]+/).filter(Boolean);
  if (words.some((w) => w.startsWith(term))) return 76;

  if (nameLower.includes(term)) return 64;

  const pathTail = (app.launchPath.split("\\").pop() ?? "").toLowerCase();
  if (pathTail.startsWith(term)) return 52;
  if (pathTail.includes(term)) return 42;

  if (!allowSubsequence) return 0;

  // Ordered subsequence fuzzy match (e.g. "vsc" -> "Visual Studio Code").
  let qi = 0;
  let firstIdx = -1;
  let lastIdx = 0;
  for (let i = 0; i < nameLower.length && qi < term.length; i += 1) {
    if (nameLower[i] === term[qi]) {
      if (firstIdx === -1) firstIdx = i;
      lastIdx = i;
      qi += 1;
    }
  }
  if (qi === term.length) {
    const compactness = Math.max(0, 20 - Math.floor((lastIdx - firstIdx) / 2));
    return 20 + compactness;
  }

  return 0;
}

export function scoreAppMatch(queryLower: string, app: InstalledApp): number {
  const terms = expandSearchAliases(queryLower);
  if (terms.length === 0) return 0;

  let best = scoreSingleTerm(terms[0], app, true);
  for (let i = 1; i < terms.length; i += 1) {
    const raw = scoreSingleTerm(terms[i], app, false);
    if (raw > 0) {
      best = Math.max(best, Math.round(raw * 0.9));
    }
  }
  return best;
}

export interface AlphabetAppGroup {
  letter: string;
  apps: InstalledApp[];
}

export const ALPHABET_RAIL_LETTERS: readonly string[] = [
  "A",
  "B",
  "C",
  "D",
  "E",
  "F",
  "G",
  "H",
  "I",
  "J",
  "K",
  "L",
  "M",
  "N",
  "O",
  "P",
  "Q",
  "R",
  "S",
  "T",
  "U",
  "V",
  "W",
  "X",
  "Y",
  "Z",
  "#",
] as const;

const FRECENCY_HALF_LIFE_HOURS = 72;

export function normalizeAppLaunchKey(rawPath: string): string {
  return rawPath.trim().replace(/\//g, "\\").toLowerCase();
}

export function computeAppFrecencyScore(
  stat: Pick<AppLaunchStat, "launchCount" | "lastLaunchedMs">,
  nowMs: number,
): number {
  if (!Number.isFinite(stat.launchCount) || stat.launchCount <= 0) {
    return 0;
  }
  const ageMs = Math.max(0, nowMs - stat.lastLaunchedMs);
  const ageHours = ageMs / 3_600_000;
  const decay = Math.pow(0.5, ageHours / FRECENCY_HALF_LIFE_HOURS);
  return stat.launchCount * (0.35 + 1.65 * decay);
}

export function selectFrequentApps(
  apps: readonly InstalledApp[],
  stats: readonly AppLaunchStat[],
  maxCount = 5,
  nowMs = Date.now(),
): InstalledApp[] {
  const limit = Math.max(0, Math.floor(maxCount));
  if (limit === 0 || apps.length === 0 || stats.length === 0) {
    return [];
  }

  const appByKey = new Map<string, InstalledApp>();
  for (const app of apps) {
    const key = normalizeAppLaunchKey(app.launchPath);
    if (key && !appByKey.has(key)) {
      appByKey.set(key, app);
    }
  }

  const ranked: Array<{ app: InstalledApp; score: number; lastLaunchedMs: number }> = [];
  const seenAppIds = new Set<string>();
  for (const stat of stats) {
    const key = normalizeAppLaunchKey(stat.appKey);
    const app = appByKey.get(key);
    if (!app || seenAppIds.has(app.id)) continue;
    const score = computeAppFrecencyScore(stat, nowMs);
    if (score <= 0) continue;
    seenAppIds.add(app.id);
    ranked.push({ app, score, lastLaunchedMs: stat.lastLaunchedMs });
  }

  ranked.sort((a, b) => {
    if (b.score !== a.score) return b.score - a.score;
    if (b.lastLaunchedMs !== a.lastLaunchedMs) return b.lastLaunchedMs - a.lastLaunchedMs;
    return a.app.name.localeCompare(b.app.name);
  });

  return ranked.slice(0, limit).map((entry) => entry.app);
}

export interface DefaultSearchView {
  frequentCount: number;
  items: SearchResultItem[];
}

export function buildDefaultSearchView(
  apps: readonly InstalledApp[],
  stats: readonly AppLaunchStat[],
  maxFrequent = 5,
  maxTotal = 10,
  nowMs = Date.now(),
): DefaultSearchView {
  const frequentApps = selectFrequentApps(apps, stats, maxFrequent, nowMs);
  const frequentIds = new Set(frequentApps.map((app) => app.id));
  const items: SearchResultItem[] = [];

  for (const app of frequentApps) {
    items.push({
      id: app.id,
      kind: "app",
      title: app.name,
      subtitle: compactLaunchPath(app.launchPath),
      app,
    });
  }

  const remainingLimit = Math.max(0, maxTotal - items.length);
  let addedOther = 0;
  for (const app of apps) {
    if (addedOther >= remainingLimit) break;
    if (frequentIds.has(app.id)) continue;
    items.push({
      id: app.id,
      kind: "app",
      title: app.name,
      subtitle: compactLaunchPath(app.launchPath),
      app,
    });
    addedOther += 1;
  }

  return {
    frequentCount: frequentApps.length,
    items,
  };
}

export function resolveActiveAlphabetLetter(
  groupOffsets: ReadonlyArray<{ letter: string; offsetTop: number }>,
  scrollTop: number,
  thresholdPx = 12,
): string | null {
  if (groupOffsets.length === 0) return null;
  const target = Math.max(0, scrollTop) + Math.max(0, thresholdPx);
  let active = groupOffsets[0].letter;
  for (const entry of groupOffsets) {
    if (entry.offsetTop <= target) {
      active = entry.letter;
    } else {
      break;
    }
  }
  return active;
}

export function resolveRailLetterFromPointerY(
  clientY: number,
  railTop: number,
  railHeight: number,
  letters: readonly string[],
): string | null {
  if (letters.length === 0 || !Number.isFinite(railHeight) || railHeight <= 0) {
    return null;
  }
  const ratio = Math.min(1, Math.max(0, (clientY - railTop) / railHeight));
  const idx = Math.min(letters.length - 1, Math.floor(ratio * letters.length));
  return letters[idx] ?? null;
}

export function getAlphabetGroupKey(appName: string): string {
  const first = appName.trim().charAt(0).toUpperCase();
  if (first >= "A" && first <= "Z") {
    return first;
  }
  return "#";
}

export function groupAppsAlphabetically(
  apps: readonly InstalledApp[],
): AlphabetAppGroup[] {
  const sorted = [...apps].sort((a, b) =>
    a.name.trim().localeCompare(b.name.trim(), undefined, {
      sensitivity: "base",
      numeric: true,
    }),
  );

  const buckets = new Map<string, InstalledApp[]>();
  for (const app of sorted) {
    const key = getAlphabetGroupKey(app.name);
    const list = buckets.get(key);
    if (list) {
      list.push(app);
    } else {
      buckets.set(key, [app]);
    }
  }

  const letters = Array.from(buckets.keys())
    .filter((k) => k !== "#")
    .sort((a, b) => a.localeCompare(b));
  if (buckets.has("#")) {
    letters.push("#");
  }

  return letters.map((letter) => ({
    letter,
    apps: buckets.get(letter) ?? [],
  }));
}

export function compactLaunchPath(launchPath: string): string {
  if (launchPath.toLowerCase().startsWith("shell:appsfolder\\")) {
    return "Windows App";
  }
  const parts = launchPath.split("\\").filter(Boolean);
  if (parts.length <= 2) return launchPath;
  return `...\\${parts.slice(-2).join("\\")}`;
}

export type SearchNavigationKey =
  | "ArrowUp"
  | "ArrowDown"
  | "ArrowLeft"
  | "ArrowRight";

export function resolveSearchNextIndex(params: {
  currentIndex: number;
  key: SearchNavigationKey;
  totalCount: number;
  frequentCount: number;
  isHorizontalFrequentActive: boolean;
}): number | null {
  const total = Math.floor(params.totalCount);
  if (!Number.isFinite(total) || total <= 0) {
    return null;
  }

  const rawCur = Number.isFinite(params.currentIndex)
    ? Math.trunc(params.currentIndex)
    : 0;
  const current = ((rawCur % total) + total) % total;
  const freq = Math.max(0, Math.min(total, Math.floor(params.frequentCount)));

  if (params.isHorizontalFrequentActive && freq > 0) {
    if (current < freq) {
      switch (params.key) {
        case "ArrowRight":
          return (current + 1) % freq;
        case "ArrowLeft":
          return (current - 1 + freq) % freq;
        case "ArrowDown":
          return total > freq ? freq : current;
        case "ArrowUp":
          return total - 1;
      }
    }

    switch (params.key) {
      case "ArrowDown":
        return (current + 1) % total;
      case "ArrowUp":
        return current === freq ? 0 : current - 1;
      case "ArrowLeft":
      case "ArrowRight":
        return null;
    }
  }

  switch (params.key) {
    case "ArrowDown":
      return (current + 1) % total;
    case "ArrowUp":
      return (current - 1 + total) % total;
    case "ArrowLeft":
    case "ArrowRight":
      return null;
  }
}

export function buildSearchResults(
  rawQuery: string,
  apps: InstalledApp[],
  maxResults = 9,
): SearchResultItem[] {
  const trimmed = rawQuery.trim();
  const items: SearchResultItem[] = [];

  const math = evaluateInlineMath(trimmed);
  if (math) {
    items.push({
      id: "calc-result",
      kind: "calculator",
      title: math.formatted,
      subtitle: `${math.expression} • Press Enter to copy`,
      copyValue: math.formatted,
    });
  }

  const exactCmd = matchQuickCommand(trimmed);
  if (exactCmd) {
    items.push({
      id: exactCmd.id,
      kind: "command",
      title: exactCmd.title,
      subtitle: exactCmd.subtitle,
      commandText: exactCmd.commandText,
      requiresConfirm: exactCmd.requiresConfirm,
      accent: exactCmd.accent,
    });
  }

  if (!trimmed) {
    for (const app of apps.slice(0, maxResults)) {
      items.push({
        id: app.id,
        kind: "app",
        title: app.name,
        subtitle: compactLaunchPath(app.launchPath),
        app,
      });
    }
    return items;
  }

  const queryLower = trimmed.toLowerCase();
  const scoredApps = apps
    .map((app) => ({ app, score: scoreAppMatch(queryLower, app) }))
    .filter((entry) => entry.score > 0)
    .sort((a, b) => {
      if (b.score !== a.score) return b.score - a.score;
      return a.app.name.localeCompare(b.app.name);
    })
    .slice(0, maxResults);

  for (const { app } of scoredApps) {
    items.push({
      id: app.id,
      kind: "app",
      title: app.name,
      subtitle: compactLaunchPath(app.launchPath),
      app,
    });
  }

  if (!exactCmd) {
    for (const partial of matchPartialCommands(trimmed)) {
      items.push({
        id: partial.id,
        kind: "command",
        title: partial.title,
        subtitle: partial.subtitle,
        commandText: partial.commandText,
        requiresConfirm: partial.requiresConfirm,
        accent: partial.accent,
      });
    }
  }

  return items.slice(0, maxResults);
}
