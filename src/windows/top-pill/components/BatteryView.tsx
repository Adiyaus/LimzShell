import { m } from "framer-motion";
import {
  IconBatteryCharging,
  IconBluetooth,
  IconGamepad,
  IconHeadphones,
  IconKeyboard,
  IconLaptop,
  IconMouse,
  IconRefresh,
  IconZap,
} from "@/components/icons/ShellIcons";
import type { BatteryDevice } from "@/types/ipc";
import { formatEtaMinutes, getBatteryColorClass } from "../topPillHelpers";

interface BatteryViewProps {
  devices: BatteryDevice[];
  onRefresh: () => void;
}

function DeviceIcon({ device }: { device: BatteryDevice }) {
  const iconTone = device.isCharging
    ? "text-[var(--semantic-emerald)]"
    : device.percentage <= 20
      ? "text-[var(--semantic-crimson)]"
      : "text-[var(--shell-text-secondary)]";
  const isActive = device.isCharging || device.percentage <= 20;
  const glowColor = device.isCharging
    ? "var(--semantic-emerald-border)"
    : "var(--semantic-crimson-border)";

  if (device.source === "laptop") {
    return device.isCharging ? (
      <IconBatteryCharging
        active={isActive}
        glowColor={glowColor}
        className={`h-[19px] w-[19px] shrink-0 ${iconTone}`}
      />
    ) : (
      <IconLaptop
        active={isActive}
        glowColor={glowColor}
        className={`h-[19px] w-[19px] shrink-0 ${iconTone}`}
      />
    );
  }
  const lower = device.name.toLowerCase();
  if (lower.includes("mouse")) {
    return (
      <IconMouse
        active={isActive}
        glowColor={glowColor}
        className={`h-[19px] w-[19px] shrink-0 ${iconTone}`}
      />
    );
  }
  if (lower.includes("keyboard") || lower.includes("keychron")) {
    return (
      <IconKeyboard
        active={isActive}
        glowColor={glowColor}
        className={`h-[19px] w-[19px] shrink-0 ${iconTone}`}
      />
    );
  }
  if (lower.includes("controller") || lower.includes("xbox") || lower.includes("dualsense")) {
    return (
      <IconGamepad
        active={isActive}
        glowColor={glowColor}
        className={`h-[19px] w-[19px] shrink-0 ${iconTone}`}
      />
    );
  }
  if (
    lower.includes("buds") ||
    lower.includes("pods") ||
    lower.includes("wh-") ||
    lower.includes("wf-") ||
    lower.includes("head") ||
    lower.includes("audio")
  ) {
    return (
      <IconHeadphones
        active={isActive}
        glowColor={glowColor}
        className={`h-[19px] w-[19px] shrink-0 ${iconTone}`}
      />
    );
  }
  return (
    <IconBluetooth
      active={isActive}
      glowColor={glowColor}
      className={`h-[19px] w-[19px] shrink-0 ${iconTone}`}
    />
  );
}

export function BatteryView({ devices, onRefresh }: BatteryViewProps) {
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between">
        <span className="section-label tabular-nums">Power &amp; Bluetooth ({devices.length})</span>
        <m.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onRefresh}
          title="Refresh battery devices"
          aria-label="Refresh battery devices"
          className="ui-transition flex h-7 items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-2.5 text-[12.5px] font-medium text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
        >
          <IconRefresh className="h-3.5 w-3.5" />
          <span>Scan</span>
        </m.button>
      </div>

      {devices.length === 0 ? (
        <div className="border-t border-[var(--shell-divider)] py-4 text-center">
          <p className="text-[14px] font-medium text-[var(--shell-text-primary)]">
            No battery sensors detected
          </p>
          <p className="mt-0.5 text-[13px] text-[var(--shell-text-secondary)]">
            Connect a Bluetooth device or laptop power telemetry
          </p>
        </div>
      ) : (
        <div
          data-pill-scrollable="true"
          className="pill-scroll flex max-h-[126px] flex-col divide-y divide-[var(--shell-divider)] overflow-y-auto border-t border-[var(--shell-divider)] pr-0.5"
        >
          {devices.map((device) => {
            const eta = formatEtaMinutes(device.estimatedMinutesRemaining);
            const barClass = getBatteryColorClass(device.percentage, device.isCharging);

            return (
              <div
                key={device.id}
                className="group ui-transition relative rounded-[var(--shell-radius-sm)] py-2 pr-1.5 pl-2.5 hover:bg-[var(--shell-hover-bg)]"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-2.5">
                    <DeviceIcon device={device} />
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <p className="truncate text-[14px] font-medium tracking-[-0.015em] text-[var(--shell-text-primary)]">
                          {device.name}
                        </p>
                        {device.isCharging && (
                          <IconZap className="h-3.5 w-3.5 shrink-0 text-[var(--semantic-emerald)]" />
                        )}
                      </div>
                      <p className="text-[12px] text-[var(--shell-text-secondary)]">
                        {device.source === "laptop"
                          ? device.isCharging
                            ? "AC Charging"
                            : (eta ?? "On Battery")
                          : device.source === "bluetoothLe"
                            ? "Bluetooth LE"
                            : "Bluetooth"}
                      </p>
                    </div>
                  </div>

                  <span className="text-[13.5px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)] tabular-nums">
                    {device.percentage}%
                  </span>
                </div>

                <div className="recessed-well mt-1.5 h-[3px] w-full overflow-hidden rounded-full">
                  <m.div
                    animate={{ scaleX: Math.min(1, Math.max(0, device.percentage / 100)) }}
                    transition={{ type: "spring", stiffness: 280, damping: 30, mass: 0.7 }}
                    className={`h-full w-full origin-left rounded-full ${barClass}`}
                    style={{ willChange: "transform" }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
