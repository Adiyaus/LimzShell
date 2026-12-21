import type {
  AudioSessionVolume,
  MicrophoneStatus,
  PrivacyIndicatorState,
} from "../../types/ipc.ts";

export interface OptimisticSessionOverride {
  volumePercent: number;
  isMuted: boolean;
  updatedAtMs: number;
}

export const OPTIMISTIC_SESSION_TTL_MS = 1200;

export function mergePolledAudioSessions(
  polled: AudioSessionVolume[],
  overrides: Record<string, OptimisticSessionOverride>,
  nowMs: number,
  ttlMs = OPTIMISTIC_SESSION_TTL_MS,
): AudioSessionVolume[] {
  return polled.map((session) => {
    const pending = overrides[session.sessionId];
    if (!pending || nowMs - pending.updatedAtMs > ttlMs) {
      return session;
    }
    return {
      ...session,
      volumePercent: Math.max(0, Math.min(100, Math.round(pending.volumePercent))),
      isMuted: pending.isMuted,
    };
  });
}

export function formatPrivacyTooltip(privacy: PrivacyIndicatorState): string {
  const parts: string[] = [];
  if (privacy.cameraActive) {
    const apps = privacy.cameraApps.length > 0 ? privacy.cameraApps.join(", ") : "Active";
    parts.push(`Camera: ${apps}`);
  }
  if (privacy.micActive) {
    const apps = privacy.micApps.length > 0 ? privacy.micApps.join(", ") : "Active";
    parts.push(privacy.micMuted ? `Mic (Muted): ${apps}` : `Mic: ${apps}`);
  }
  return parts.join(" · ");
}

export function formatActivePrivacySummary(privacy: PrivacyIndicatorState): string | null {
  if (!privacy.cameraActive && !privacy.micActive) {
    return null;
  }
  return formatPrivacyTooltip(privacy);
}

export function formatMicStatusLabel(mic: MicrophoneStatus): string {
  if (!mic.available) return "No Mic";
  return mic.muted ? "Muted" : "Live";
}
