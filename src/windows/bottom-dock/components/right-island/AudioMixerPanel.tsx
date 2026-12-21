import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion, type Transition } from "framer-motion";
import {
  IconArrowLeft,
  IconCheck,
  IconExternalLink,
  IconHeadphones,
  IconRefresh,
  IconSpeaker,
  IconVolumeHigh,
  IconVolumeMute,
} from "@/components/icons/ShellIcons";
import type {
  AudioOutputDevice,
  AudioSessionVolume,
  QuickControlsState,
} from "@/types/ipc";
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
  const [audioDevices, setAudioDevices] = useState<AudioOutputDevice[]>([]);
  const [audioSessions, setAudioSessions] = useState<AudioSessionVolume[]>([]);
  const [loadingSound, setLoadingSound] = useState(false);
  const [soundNotice, setSoundNotice] = useState<string | null>(null);

  const loadSoundPanel = useCallback(() => {
    setLoadingSound(true);
    setSoundNotice(null);
    void Promise.allSettled([
      invoke<AudioOutputDevice[]>("list_audio_output_devices"),
      invoke<AudioSessionVolume[]>("list_audio_sessions"),
    ])
      .then(([devRes, sessRes]) => {
        setAudioDevices(devRes.status === "fulfilled" ? devRes.value : []);
        setAudioSessions(sessRes.status === "fulfilled" ? sessRes.value : []);
      })
      .finally(() => setLoadingSound(false));
  }, []);

  useEffect(() => {
    loadSoundPanel();
  }, [loadSoundPanel]);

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
    setAudioSessions((prev) =>
      prev.map((s) =>
        s.sessionId === sessionId
          ? { ...s, volumePercent: nextPct, isMuted: nextPct > 0 ? false : s.isMuted }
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
    const nextMuted = !currentMuted;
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
            className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
          >
            <IconArrowLeft className="h-4 w-4" />
          </motion.button>
          <span className="text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
            Sound Mixer
          </span>
        </div>

        <div className="flex items-center gap-2">
          <span className="text-[12.5px] font-medium text-[#949BA8] tabular-nums">
            {controls.isMuted ? "Muted" : `${controls.volumePercent}%`}
          </span>
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => {
              onRefreshControls?.();
              loadSoundPanel();
            }}
            disabled={loadingSound}
            title="Refresh audio devices & apps"
            aria-label="Refresh audio devices and apps"
            className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-40"
          >
            <IconRefresh className={`h-4 w-4 ${loadingSound ? "animate-spin" : ""}`} />
          </motion.button>
        </div>
      </div>

      <div className="border-t border-white/[0.065] pt-2.5 pb-2">
        <p className="section-label mb-1.5">Output device</p>
        {audioDevices.length === 0 ? (
          <p className="py-2 text-[12.5px] text-[#949BA8]">
            {loadingSound ? "Loading output devices..." : "No active output devices"}
          </p>
        ) : (
          <div className="pill-scroll max-h-[108px] divide-y divide-white/[0.05] overflow-y-auto pr-0.5">
            {audioDevices.map((dev) => (
              <motion.button
                key={dev.id}
                type="button"
                whileTap={{ scale: 0.97 }}
                onClick={() => handleSelectAudioDevice(dev.id)}
                className={`ui-transition relative flex w-full items-center justify-between gap-2 rounded-[10px] py-2 pr-2 pl-3.5 text-left ${
                  dev.isDefault
                    ? "surface-selected text-[#F8FAFC]"
                    : "text-[#CBD5E1] hover:bg-white/[0.055] hover:text-[#F8FAFC]"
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
                        dev.isDefault ? "text-[#F8FAFC]" : "text-[#949BA8]"
                      }`}
                    />
                  ) : (
                    <IconSpeaker
                      active={dev.isDefault}
                      className={`h-[18px] w-[18px] shrink-0 ${
                        dev.isDefault ? "text-[#F8FAFC]" : "text-[#949BA8]"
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

      <div className="border-t border-white/[0.065] pt-2.5">
        <p className="section-label mb-1.5">App volume</p>
        {audioSessions.length === 0 ? (
          <p className="py-3 text-center text-[12.5px] text-[#949BA8]">
            {loadingSound ? "Reading audio sessions..." : "No active app audio streams"}
          </p>
        ) : (
          <div className="pill-scroll max-h-[146px] divide-y divide-white/[0.05] overflow-y-auto pr-0.5">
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
                      <IconSpeaker className="h-4 w-4 shrink-0 text-[#949BA8]" />
                    )}
                    <span className="truncate text-[13.5px] font-medium text-[#F8FAFC]">
                      {sess.name}
                    </span>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <span className="text-[12.5px] font-medium text-[#CBD5E1] tabular-nums">
                      {sess.isMuted ? "Muted" : `${sess.volumePercent}%`}
                    </span>
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={() =>
                        handleSessionMuteToggle(sess.sessionId, sess.isMuted)
                      }
                      aria-label={`Mute ${sess.name}`}
                      className={`ui-transition flex h-6 w-6 items-center justify-center rounded-[8px] hover:bg-white/[0.08] ${
                        sess.isMuted
                          ? "text-[#F87171] opacity-100"
                          : "text-[#949BA8] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 hover:text-[#F8FAFC] focus-visible:opacity-100"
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
                  accentClass={sess.isMuted ? "bg-[#646B78]" : "bg-[var(--accent-primary)]"}
                />
              </div>
            ))}
          </div>
        )}
      </div>

      {soundNotice && (
        <p className="mt-1.5 text-[12px] text-[#FBBF24]">{soundNotice}</p>
      )}

      <div className="mt-2.5 flex items-center justify-between border-t border-white/[0.065] pt-2.5">
        <span className="text-[12px] text-[#949BA8] tabular-nums">
          {audioSessions.length} active {audioSessions.length === 1 ? "app" : "apps"}
        </span>
        <button
          type="button"
          onClick={() => onOpenSettings("ms-settings:sound")}
          className="ui-transition flex items-center gap-1 text-[12px] text-[#949BA8] hover:text-[#F8FAFC]"
        >
          <span>Windows Sound Settings</span>
          <IconExternalLink className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
