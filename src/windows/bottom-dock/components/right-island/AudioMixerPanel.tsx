import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion, type Transition } from "framer-motion";
import {
  IconArrowLeft,
  IconCheck,
  IconExternalLink,
  IconHeadphones,
  IconMic,
  IconMicOff,
  IconRefresh,
  IconSpeaker,
  IconVolumeHigh,
  IconVolumeMute,
} from "@/components/icons/ShellIcons";
import { recordDiagnosticError } from "@/lib/diagnostics";
import { useShellStore } from "@/stores/useShellStore";
import type {
  AudioOutputDevice,
  AudioSessionVolume,
  MicrophoneStatus,
  QuickControlsState,
} from "@/types/ipc";
import {
  formatMicStatusLabel,
  mergePolledAudioSessions,
  type OptimisticSessionOverride,
} from "../../audioPrivacyHelpers";
import { OledSlider } from "../../MorphingIslandShell";

interface AudioMixerPanelProps {
  controls: QuickControlsState;
  indicatorTransition: Transition;
  onBack: () => void;
  onRefreshControls?: () => void;
  onOpenSettings: (uri: string) => void;
}

export function AudioMixerPanel({
  controls,
  indicatorTransition,
  onBack,
  onRefreshControls,
  onOpenSettings,
}: AudioMixerPanelProps) {
  const micStatus = useShellStore((s) => s.micStatus);
  const setMicStatus = useShellStore((s) => s.setMicStatus);
  const [audioDevices, setAudioDevices] = useState<AudioOutputDevice[]>([]);
  const [audioSessions, setAudioSessions] = useState<AudioSessionVolume[]>([]);
  const [loadingSound, setLoadingSound] = useState(false);
  const [soundNotice, setSoundNotice] = useState<string | null>(null);
  const optimisticOverridesRef = useRef<Record<string, OptimisticSessionOverride>>({});

  const loadSoundPanel = useCallback((silent = false) => {
    if (!silent) {
      setLoadingSound(true);
      setSoundNotice(null);
    }
    void Promise.allSettled([
      invoke<AudioOutputDevice[]>("list_audio_output_devices"),
      invoke<AudioSessionVolume[]>("list_audio_sessions"),
      invoke<MicrophoneStatus>("get_microphone_status"),
    ])
      .then(([devRes, sessRes, micRes]) => {
        if (devRes.status === "fulfilled") {
          setAudioDevices(devRes.value);
        } else if (!silent) {
          setAudioDevices([]);
        }
        if (sessRes.status === "fulfilled") {
          setAudioSessions(
            mergePolledAudioSessions(
              sessRes.value,
              optimisticOverridesRef.current,
              Date.now(),
            ),
          );
        } else if (!silent) {
          setAudioSessions([]);
        }
        if (micRes.status === "fulfilled") {
          setMicStatus(micRes.value);
        }
      })
      .finally(() => {
        if (!silent) setLoadingSound(false);
      });
  }, [setMicStatus]);

  useEffect(() => {
    loadSoundPanel(false);
    const timer = window.setInterval(() => loadSoundPanel(true), 2500);
    return () => window.clearInterval(timer);
  }, [loadSoundPanel]);

  const handleToggleMicMute = () => {
    if (!micStatus.available) return;
    const optimisticMuted = !micStatus.muted;
    setMicStatus({ ...micStatus, muted: optimisticMuted });
    void invoke<MicrophoneStatus>("toggle_microphone_mute")
      .then(setMicStatus)
      .catch((err) => {
        recordDiagnosticError("audio.toggle_microphone_mute", err);
        void invoke<MicrophoneStatus>("get_microphone_status")
          .then(setMicStatus)
          .catch(() => {});
      });
  };

  const handleSelectAudioDevice = (deviceId: string) => {
    setSoundNotice(null);
    void invoke("set_default_audio_device", { deviceId })
      .then(() => {
        setAudioDevices((prev) =>
          prev.map((d) => ({ ...d, isDefault: d.id === deviceId })),
        );
        window.setTimeout(() => {
          onRefreshControls?.();
          loadSoundPanel();
        }, 250);
      })
      .catch((err) => {
        setSoundNotice(
          typeof err === "string"
            ? err
            : "Switching output blocked; use Windows Sound Settings.",
        );
      });
  };

  const handleSessionVolumeChange = (sessionId: string, nextPct: number) => {
    const current = audioSessions.find((s) => s.sessionId === sessionId);
    const nextMuted = nextPct > 0 ? false : (current?.isMuted ?? false);
    optimisticOverridesRef.current[sessionId] = {
      volumePercent: nextPct,
      isMuted: nextMuted,
      updatedAtMs: Date.now(),
    };
    setAudioSessions((prev) =>
      prev.map((s) =>
        s.sessionId === sessionId
          ? { ...s, volumePercent: nextPct, isMuted: nextMuted }
          : s,
      ),
    );
    void invoke<number>("set_app_session_volume", { sessionId, percent: nextPct }).catch(
      () => {},
    );
    if (current?.isMuted && nextPct > 0) {
      void invoke<boolean>("set_app_session_mute", { sessionId, muted: false }).catch(
        () => {},
      );
    }
  };

  const handleSessionMuteToggle = (sessionId: string, currentMuted: boolean) => {
    const current = audioSessions.find((s) => s.sessionId === sessionId);
    const nextMuted = !currentMuted;
    optimisticOverridesRef.current[sessionId] = {
      volumePercent: current?.volumePercent ?? 100,
      isMuted: nextMuted,
      updatedAtMs: Date.now(),
    };
    setAudioSessions((prev) =>
      prev.map((s) => (s.sessionId === sessionId ? { ...s, isMuted: nextMuted } : s)),
    );
    void invoke<boolean>("set_app_session_mute", { sessionId, muted: nextMuted }).catch(
      () => {},
    );
  };

  return (
    <div>
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onBack}
            aria-label="Back to Control Center"
            title="Back"
            className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
          >
            <IconArrowLeft className="h-4 w-4" />
          </motion.button>
          <span className="text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
            Sound Mixer
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={handleToggleMicMute}
            disabled={!micStatus.available}
            aria-pressed={micStatus.available ? micStatus.muted : false}
            aria-label={
              micStatus.available
                ? micStatus.muted
                  ? "Unmute Microphone"
                  : "Mute Microphone"
                : "No Microphone Available"
            }
            title={
              micStatus.available
                ? `${micStatus.deviceName ?? "Microphone"} · ${formatMicStatusLabel(micStatus)}`
                : "No microphone detected"
            }
            className={`ui-transition flex h-7 items-center gap-1 rounded-[var(--shell-radius-inner)] px-2 text-[12px] font-medium disabled:cursor-not-allowed disabled:opacity-40 ${
              micStatus.available && micStatus.muted
                ? "bg-[var(--semantic-crimson-soft)] text-[var(--semantic-crimson)] hover:brightness-105"
                : "text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            }`}
          >
            {micStatus.muted ? (
              <IconMicOff active className="h-3.5 w-3.5 shrink-0 text-[var(--semantic-crimson)]" />
            ) : (
              <IconMic className="h-3.5 w-3.5 shrink-0" />
            )}
            <span>{formatMicStatusLabel(micStatus)}</span>
          </motion.button>
          <span className="text-[12.5px] font-medium text-[var(--shell-text-secondary)] tabular-nums">
            {controls.isMuted ? "Muted" : `${controls.volumePercent}%`}
          </span>
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => {
              onRefreshControls?.();
              loadSoundPanel(false);
            }}
            disabled={loadingSound}
            title="Refresh audio devices & apps"
            aria-label="Refresh audio devices and apps"
            className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-40"
          >
            <IconRefresh className={`h-4 w-4 ${loadingSound ? "animate-spin" : ""}`} />
          </motion.button>
        </div>
      </div>

      <div className="border-t border-[var(--shell-divider)] pt-2.5 pb-2">
        <p className="section-label mb-1.5">Output device</p>
        {audioDevices.length === 0 ? (
          <p className="py-2 text-[12.5px] text-[var(--shell-text-secondary)]">
            {loadingSound ? "Loading output devices..." : "No active output devices"}
          </p>
        ) : (
          <div className="pill-scroll max-h-[108px] divide-y divide-[var(--shell-divider)] overflow-y-auto pr-0.5">
            {audioDevices.map((dev) => (
              <motion.button
                key={dev.id}
                type="button"
                whileTap={{ scale: 0.97 }}
                onClick={() => handleSelectAudioDevice(dev.id)}
                className={`ui-transition relative flex w-full items-center justify-between gap-2 rounded-[var(--shell-radius-sm)] py-2 pr-2 pl-3.5 text-left ${
                  dev.isDefault
                    ? "surface-selected text-[var(--shell-text-primary)]"
                    : "text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
                }`}
              >
                {dev.isDefault && (
                  <motion.span
                    layoutId="sound-output-active-bar"
                    transition={indicatorTransition}
                    aria-hidden="true"
                    className="active-indicator-v absolute top-2 bottom-2 left-1"
                  />
                )}
                <div className="flex min-w-0 flex-1 items-center gap-2">
                  {dev.name.toLowerCase().includes("head") ||
                  dev.name.toLowerCase().includes("buds") ||
                  dev.name.toLowerCase().includes("pods") ? (
                    <IconHeadphones
                      active={dev.isDefault}
                      className={`h-[18px] w-[18px] shrink-0 ${
                        dev.isDefault
                          ? "text-[var(--shell-text-primary)]"
                          : "text-[var(--shell-text-secondary)]"
                      }`}
                    />
                  ) : (
                    <IconSpeaker
                      active={dev.isDefault}
                      className={`h-[18px] w-[18px] shrink-0 ${
                        dev.isDefault
                          ? "text-[var(--shell-text-primary)]"
                          : "text-[var(--shell-text-secondary)]"
                      }`}
                    />
                  )}
                  <span className="truncate text-[13.5px] font-medium">{dev.name}</span>
                </div>
                {dev.isDefault && (
                  <IconCheck className="h-4 w-4 shrink-0 text-[var(--accent-primary)]" />
                )}
              </motion.button>
            ))}
          </div>
        )}
      </div>

      <div className="border-t border-[var(--shell-divider)] pt-2.5">
        <p className="section-label mb-1.5">App volume</p>
        {audioSessions.length === 0 ? (
          <p className="py-3 text-center text-[12.5px] text-[var(--shell-text-secondary)]">
            {loadingSound ? "Reading audio sessions..." : "No active app audio streams"}
          </p>
        ) : (
          <div className="pill-scroll max-h-[146px] divide-y divide-[var(--shell-divider)] overflow-y-auto pr-0.5">
            {audioSessions.map((sess) => (
              <div key={sess.sessionId} className="group py-2">
                <div className="mb-1.5 flex items-center justify-between gap-2">
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    {sess.iconBase64 ? (
                      <img
                        src={sess.iconBase64}
                        alt=""
                        width={16}
                        height={16}
                        draggable={false}
                        className="h-4 w-4 shrink-0 object-contain"
                      />
                    ) : (
                      <IconSpeaker className="h-4 w-4 shrink-0 text-[var(--shell-text-secondary)]" />
                    )}
                    <span className="truncate text-[13.5px] font-medium text-[var(--shell-text-primary)]">
                      {sess.name}
                    </span>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <span className="text-[12.5px] font-medium text-[var(--shell-text-body)] tabular-nums">
                      {sess.isMuted ? "Muted" : `${sess.volumePercent}%`}
                    </span>
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={() =>
                        handleSessionMuteToggle(sess.sessionId, sess.isMuted)
                      }
                      aria-pressed={sess.isMuted}
                      aria-label={sess.isMuted ? `Unmute ${sess.name}` : `Mute ${sess.name}`}
                      className={`ui-transition flex h-6 w-6 items-center justify-center rounded-[var(--shell-radius-inner)] hover:bg-[var(--shell-active-bg)] ${
                        sess.isMuted
                          ? "text-[var(--semantic-crimson)] opacity-100"
                          : "text-[var(--shell-text-secondary)] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 hover:text-[var(--shell-text-primary)] focus-visible:opacity-100"
                      }`}
                    >
                      {sess.isMuted ? (
                        <IconVolumeMute className="h-3.5 w-3.5" />
                      ) : (
                        <IconVolumeHigh className="h-3.5 w-3.5" />
                      )}
                    </motion.button>
                  </div>
                </div>

                <OledSlider
                  compact
                  value={sess.isMuted ? 0 : sess.volumePercent}
                  onChange={(next) => handleSessionVolumeChange(sess.sessionId, next)}
                  ariaLabel={`${sess.name} Volume`}
                  accentClass={
                    sess.isMuted
                      ? "bg-[var(--shell-icon-muted)]"
                      : "bg-[var(--accent-primary)]"
                  }
                />
              </div>
            ))}
          </div>
        )}
      </div>

      {soundNotice && (
        <p className="mt-1.5 text-[12px] text-[var(--semantic-amber)]">{soundNotice}</p>
      )}

      <div className="mt-2.5 flex items-center justify-between border-t border-[var(--shell-divider)] pt-2.5">
        <span className="text-[12px] text-[var(--shell-text-secondary)] tabular-nums">
          {audioSessions.length} active {audioSessions.length === 1 ? "app" : "apps"}
        </span>
        <button
          type="button"
          onClick={() => onOpenSettings("ms-settings:sound")}
          className="ui-transition flex items-center gap-1 text-[12px] text-[var(--shell-text-secondary)] hover:text-[var(--shell-text-primary)]"
        >
          <span>Windows Sound Settings</span>
          <IconExternalLink className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
