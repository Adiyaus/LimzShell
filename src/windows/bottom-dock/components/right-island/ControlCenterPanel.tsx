import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion, type Transition } from "framer-motion";
import {
  IconBluetooth,
  IconBluetoothOff,
  IconChevronRight,
  IconCoffee,
  IconMic,
  IconMicOff,
  IconMoon,
  IconSettings,
  IconSun,
  IconVolumeHigh,
  IconVolumeMute,
  IconWifi,
  IconWifiOff,
} from "@/components/icons/ShellIcons";
import { recordDiagnosticError } from "@/lib/diagnostics";
import { useShellStore } from "@/stores/useShellStore";
import type {
  CaffeinePreset,
  CaffeineStatus,
  MicrophoneStatus,
  QuickControlsState,
} from "@/types/ipc";
import {
  formatActivePrivacySummary,
  formatMicStatusLabel,
} from "../../audioPrivacyHelpers";
import { OledSlider } from "../../MorphingIslandShell";
import type { ControlsSubView } from "../../QuickControlsPill";
import {
  CAFFEINE_PRESET_OPTIONS,
  formatCaffeineCountdown,
} from "../../caffeineHelpers";
import { SegmentedPills } from "./SegmentedPills";

interface ControlCenterPanelProps {
  controls: QuickControlsState;
  dndEnabled: boolean;
  wifiNotice: string | null;
  btNotice: string | null;
  indicatorTransition: Transition;
  onOpenSubView: (view: Exclude<ControlsSubView, "main">) => void;
  onToggleWifi: () => void;
  onToggleBluetooth: () => void;
  onToggleDnd: () => void;
  onBrightnessChange: (nextPct: number) => void;
  onVolumeChange: (nextPct: number) => void;
  onToggleMute: () => void;
}

export function ControlCenterPanel({
  controls,
  dndEnabled,
  wifiNotice,
  btNotice,
  indicatorTransition,
  onOpenSubView,
  onToggleWifi,
  onToggleBluetooth,
  onToggleDnd,
  onBrightnessChange,
  onVolumeChange,
  onToggleMute,
}: ControlCenterPanelProps) {
  const caffeineStatus = useShellStore((s) => s.caffeineStatus);
  const setCaffeineStatus = useShellStore((s) => s.setCaffeineStatus);
  const micStatus = useShellStore((s) => s.micStatus);
  const setMicStatus = useShellStore((s) => s.setMicStatus);
  const privacyStatus = useShellStore((s) => s.privacyStatus);
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    if (!caffeineStatus.active || caffeineStatus.expiresAtMs === null) {
      return;
    }
    setNowMs(Date.now());
    const timer = window.setInterval(() => setNowMs(Date.now()), 15_000);
    return () => window.clearInterval(timer);
  }, [caffeineStatus.active, caffeineStatus.expiresAtMs]);

  const caffeineCountdown = formatCaffeineCountdown(caffeineStatus, nowMs);
  const activePrivacySummary = formatActivePrivacySummary(privacyStatus);

  const handleToggleMicMute = () => {
    if (!micStatus.available) return;
    setMicStatus({ ...micStatus, muted: !micStatus.muted });
    void invoke<MicrophoneStatus>("toggle_microphone_mute")
      .then(setMicStatus)
      .catch((err) => {
        recordDiagnosticError("controls.toggle_microphone_mute", err);
        void invoke<MicrophoneStatus>("get_microphone_status")
          .then(setMicStatus)
          .catch(() => {});
      });
  };

  const handleSelectCaffeinePreset = (preset: CaffeinePreset) => {
    void invoke<CaffeineStatus>("set_caffeine_preset", { preset })
      .then((next) => {
        setCaffeineStatus(next);
        setNowMs(Date.now());
      })
      .catch((err) => recordDiagnosticError("controls.set_caffeine_preset", err));
  };
  return (
    <div>
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <span className="text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
          Control Center
        </span>
        <div className="flex items-center gap-1">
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
            className={`ui-transition flex h-7 items-center gap-1.5 rounded-[8px] px-2 text-[12px] font-medium disabled:cursor-not-allowed disabled:opacity-40 ${
              micStatus.available && micStatus.muted
                ? "bg-[#F87171]/15 text-[#F87171] hover:bg-[#F87171]/22"
                : "text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            }`}
          >
            {micStatus.muted ? (
              <IconMicOff active className="h-[15px] w-[15px] shrink-0 text-[#F87171]" />
            ) : (
              <IconMic className="h-[15px] w-[15px] shrink-0" />
            )}
            <span>{micStatus.available ? (micStatus.muted ? "Muted" : "Mic") : "No Mic"}</span>
          </motion.button>
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onOpenSubView("shell")}
            title="Shell & Taskbar Settings"
            aria-label="Shell & Taskbar Settings"
            className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
          >
            <IconSettings className="h-[18px] w-[18px]" />
          </motion.button>
        </div>
      </div>

      {/* Zone 1: Flat Quick-Toggle Row (Wi-Fi, Bluetooth, DND) */}
      <div className="grid grid-cols-3 gap-1.5 border-t border-white/[0.065] py-2.5">
        <div
          className={`group ui-transition relative flex items-center rounded-[10px] ${
            controls.wifiEnabled ? "surface-selected" : "hover:bg-white/[0.055]"
          }`}
        >
          {controls.wifiEnabled && (
            <span
              aria-hidden="true"
              className="active-indicator-h absolute inset-x-3 bottom-0"
            />
          )}
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onToggleWifi}
            title="Toggle Wi-Fi Radio"
            className="flex min-w-0 flex-1 items-center gap-2 py-2 pr-1 pl-2 text-left"
          >
            {controls.wifiEnabled ? (
              <IconWifi active className="h-[19px] w-[19px] shrink-0 text-[#F8FAFC]" />
            ) : (
              <IconWifiOff className="h-[19px] w-[19px] shrink-0 text-[#949BA8]" />
            )}
            <div className="min-w-0">
              <p
                className={`truncate text-[13.5px] leading-tight font-medium ${
                  controls.wifiEnabled ? "text-[#F8FAFC]" : "text-[#949BA8]"
                }`}
              >
                Wi-Fi
              </p>
              <p className="truncate text-[11.5px] text-[#949BA8]">
                {controls.wifiConnected
                  ? controls.networkLabel
                  : controls.wifiEnabled
                    ? "On"
                    : "Off"}
              </p>
            </div>
          </motion.button>
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onOpenSubView("wifi")}
            title="Show Wi-Fi networks"
            aria-label="Show Wi-Fi networks"
            className="ui-transition flex h-7 w-5 shrink-0 items-center justify-center rounded-[6px] text-[#949BA8] opacity-75 hover:bg-white/[0.06] hover:text-[#F8FAFC] hover:opacity-100"
          >
            <IconChevronRight className="h-3.5 w-3.5" />
          </motion.button>
        </div>

        <div
          className={`group ui-transition relative flex items-center rounded-[10px] ${
            controls.bluetoothEnabled ? "surface-selected" : "hover:bg-white/[0.055]"
          }`}
        >
          {controls.bluetoothEnabled && (
            <span
              aria-hidden="true"
              className="active-indicator-h absolute inset-x-3 bottom-0"
            />
          )}
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onToggleBluetooth}
            title="Toggle Bluetooth Radio"
            className="flex min-w-0 flex-1 items-center gap-2 py-2 pr-1 pl-2 text-left"
          >
            {controls.bluetoothEnabled ? (
              <IconBluetooth active className="h-[19px] w-[19px] shrink-0 text-[#F8FAFC]" />
            ) : (
              <IconBluetoothOff className="h-[19px] w-[19px] shrink-0 text-[#949BA8]" />
            )}
            <div className="min-w-0">
              <p
                className={`truncate text-[13.5px] leading-tight font-medium ${
                  controls.bluetoothEnabled ? "text-[#F8FAFC]" : "text-[#949BA8]"
                }`}
              >
                BT
              </p>
              <p className="truncate text-[11.5px] text-[#949BA8]">
                {controls.bluetoothEnabled ? "On" : "Off"}
              </p>
            </div>
          </motion.button>
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onOpenSubView("bluetooth")}
            title="Show paired Bluetooth devices"
            aria-label="Show paired Bluetooth devices"
            className="ui-transition flex h-7 w-5 shrink-0 items-center justify-center rounded-[6px] text-[#949BA8] opacity-75 hover:bg-white/[0.06] hover:text-[#F8FAFC] hover:opacity-100"
          >
            <IconChevronRight className="h-3.5 w-3.5" />
          </motion.button>
        </div>

        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onToggleDnd}
          aria-pressed={dndEnabled}
          title={dndEnabled ? "Disable Do Not Disturb" : "Enable Do Not Disturb"}
          className={`ui-transition relative flex items-center gap-2 rounded-[10px] px-2.5 py-2 text-left ${
            dndEnabled ? "surface-selected" : "hover:bg-white/[0.055]"
          }`}
        >
          {dndEnabled && (
            <span
              aria-hidden="true"
              className="active-indicator-h absolute inset-x-3 bottom-0"
            />
          )}
          <IconMoon
            active={dndEnabled}
            className={`h-[19px] w-[19px] shrink-0 ${
              dndEnabled ? "text-[#F8FAFC]" : "text-[#949BA8]"
            }`}
          />
          <div className="min-w-0">
            <p
              className={`truncate text-[13.5px] leading-tight font-medium ${
                dndEnabled ? "text-[#F8FAFC]" : "text-[#949BA8]"
              }`}
            >
              DND
            </p>
            <p className="truncate text-[11.5px] text-[#949BA8]">
              {dndEnabled ? "Silent" : "Off"}
            </p>
          </div>
        </motion.button>
      </div>

      {/* Zone 2: Recessed Pill Sliders (Display Brightness & Sound Volume) */}
      <div className="space-y-3 border-t border-white/[0.065] pt-3">
        <div className="flex items-center gap-2.5">
          <div className="flex w-[84px] shrink-0 items-center gap-2 text-[13.5px] font-medium text-[#CBD5E1]">
            <IconSun
              active={controls.brightnessSupported}
              glowColor="rgba(251, 191, 36, 0.4)"
              className={`h-[18px] w-[18px] shrink-0 ${
                controls.brightnessSupported ? "text-[#F8FAFC]" : "text-[#949BA8]"
              }`}
            />
            <span>Display</span>
          </div>

          <div className="min-w-0 flex-1">
            {controls.brightnessSupported && controls.brightnessPercent !== null ? (
              <OledSlider
                value={controls.brightnessPercent}
                onChange={onBrightnessChange}
                ariaLabel="Display Brightness"
                accentClass="bg-[#F8FAFC]"
              />
            ) : (
              <div className="recessed-well h-[8px] w-full rounded-full opacity-45" />
            )}
          </div>

          <span className="w-[56px] shrink-0 text-right text-[13.5px] font-semibold text-[#F8FAFC] tabular-nums">
            {controls.brightnessSupported && controls.brightnessPercent !== null
              ? `${controls.brightnessPercent}%`
              : "N/A"}
          </span>
        </div>

        <div className="flex items-center gap-2.5">
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onToggleMute}
            title={controls.isMuted ? "Unmute Sound" : "Mute Sound"}
            className="ui-transition flex w-[84px] shrink-0 items-center gap-2 text-left text-[13.5px] font-medium text-[#CBD5E1] hover:text-[#F8FAFC]"
          >
            {controls.isMuted ? (
              <IconVolumeMute active className="h-[18px] w-[18px] shrink-0 text-[#F87171]" />
            ) : (
              <IconVolumeHigh active className="h-[18px] w-[18px] shrink-0 text-[var(--accent-primary)]" />
            )}
            <span>Sound</span>
          </motion.button>

          <div className="min-w-0 flex-1">
            <OledSlider
              value={controls.isMuted ? 0 : controls.volumePercent}
              onChange={onVolumeChange}
              ariaLabel="Master Volume"
              accentClass={controls.isMuted ? "bg-[#646B78]" : "bg-[var(--accent-primary)]"}
            />
          </div>

          <div className="flex w-[56px] shrink-0 items-center justify-end gap-0.5">
            <span className="text-[13.5px] font-semibold text-[#F8FAFC] tabular-nums">
              {controls.isMuted ? "Mute" : `${controls.volumePercent}%`}
            </span>
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={() => onOpenSubView("sound")}
              title="Sound Output & App Volume Mixer"
              aria-label="Open Sound Output and App Mixer"
              className="ui-transition flex h-6 w-4.5 shrink-0 items-center justify-center rounded-[6px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            >
              <IconChevronRight className="h-3.5 w-3.5" />
            </motion.button>
          </div>
        </div>
      </div>

      {/* Zone 3: Keep Awake (Caffeine) */}
      <div className="mt-3 border-t border-white/[0.065] pt-2.5">
        <div className="mb-1.5 flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 text-[13px] font-medium text-[#CBD5E1]">
            <IconCoffee
              active={caffeineStatus.active}
              className={`h-[17px] w-[17px] shrink-0 ${
                caffeineStatus.active
                  ? "text-[var(--accent-primary)]"
                  : "text-[#949BA8]"
              }`}
            />
            <span className={caffeineStatus.active ? "text-[#F8FAFC]" : ""}>
              Keep Awake
            </span>
          </div>
          <span
            className={`text-[12px] font-medium tabular-nums ${
              caffeineStatus.active
                ? "text-[var(--accent-primary)]"
                : "text-[#949BA8]"
            }`}
          >
            {caffeineCountdown ?? "Off"}
          </span>
        </div>
        <SegmentedPills
          ariaLabel="Keep Awake Duration"
          indicatorTransition={indicatorTransition}
          options={CAFFEINE_PRESET_OPTIONS}
          value={caffeineStatus.preset}
          onChange={handleSelectCaffeinePreset}
        />
      </div>

      {activePrivacySummary && (
        <div
          className="mt-2.5 flex items-center gap-2 border-t border-white/[0.065] pt-2 text-[12px] text-[#CBD5E1]"
          title={activePrivacySummary}
        >
          <span className="inline-flex shrink-0 items-center gap-1" aria-hidden="true">
            {privacyStatus.cameraActive && (
              <span className="h-[7px] w-[7px] rounded-full bg-[#34D399]" />
            )}
            {privacyStatus.micActive && (
              <span
                className={
                  privacyStatus.micMuted
                    ? "h-[7px] w-[7px] rounded-full border-[1.5px] border-[#F87171] bg-[#040507]"
                    : "h-[7px] w-[7px] rounded-full bg-[#FB923C]"
                }
              />
            )}
          </span>
          <span className="truncate">{activePrivacySummary}</span>
        </div>
      )}

      {(wifiNotice || btNotice) && (
        <p className="mt-2.5 border-t border-white/[0.065] pt-2 text-[12px] text-[#FBBF24]">
          {wifiNotice ?? btNotice}
        </p>
      )}
    </div>
  );
}
