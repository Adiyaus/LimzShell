import { motion } from "framer-motion";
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
    ? "text-[#34D399]"
    : device.percentage <= 20
      ? "text-[#F87171]"
      : "text-[#949BA8]";
  const isActive = device.isCharging || device.percentage <= 20;
  const glowColor = device.isCharging
    ? "rgba(52, 211, 153, 0.45)"
    : "rgba(248, 113, 113, 0.45)";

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
    return <IconMouse active={isActive} glowColor={glowColor} className={`h-[19px] w-[19px] shrink-0 ${iconTone}`} />;
  }
  if (lower.includes("keyboard") || lower.includes("keychron")) {
    return <IconKeyboard active={isActive} glowColor={glowColor} className={`h-[19px] w-[19px] shrink-0 ${iconTone}`} />;
  }
  if (lower.includes("controller") || lower.includes("xbox") || lower.includes("dualsense")) {
    return <IconGamepad active={isActive} glowColor={glowColor} className={`h-[19px] w-[19px] shrink-0 ${iconTone}`} />;
  }
  if (
    lower.includes("buds") ||
    lower.includes("pods") ||
    lower.includes("wh-") ||
    lower.includes("wf-") ||
    lower.includes("head") ||
    lower.includes("audio")
  ) {
    return <IconHeadphones active={isActive} glowColor={glowColor} className={`h-[19px] w-[19px] shrink-0 ${iconTone}`} />;
  }
  return <IconBluetooth active={isActive} glowColor={glowColor} className={`h-[19px] w-[19px] shrink-0 ${iconTone}`} />;
}

export function BatteryView({ devices, onRefresh }: BatteryViewProps) {
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between">
        <span className="section-label tabular-nums">
          Power &amp; Bluetooth ({devices.length})
        </span>
        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onRefresh}
          title="Refresh battery devices"
          aria-label="Refresh battery devices"
          className="ui-transition flex h-7 items-center gap-1.5 rounded-[8px] px-2.5 text-[12.5px] font-medium text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
        >
          <IconRefresh className="h-3.5 w-3.5" />
          <span>Scan</span>
        </motion.button>
      </div>

      {devices.length === 0 ? (
        <div className="border-t border-white/[0.065] py-4 text-center">
          <p className="text-[14px] font-medium text-[#F8FAFC]">No battery sensors detected</p>
          <p className="mt-0.5 text-[13px] text-[#949BA8]">
            Connect a Bluetooth device or laptop power telemetry
          </p>
        </div>
      ) : (
        <div
          data-pill-scrollable="true"
          className="pill-scroll flex max-h-[126px] flex-col divide-y divide-white/[0.05] overflow-y-auto border-t border-white/[0.065] pr-0.5"
        >
          {devices.map((device) => {
            const eta = formatEtaMinutes(device.estimatedMinutesRemaining);
            const barClass = getBatteryColorClass(device.percentage, device.isCharging);

            return (
              <div
                key={device.id}
                className="group ui-transition relative rounded-[10px] py-2 pr-1.5 pl-2.5 hover:bg-white/[0.055]"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-2.5">
                    <DeviceIcon device={device} />
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <p className="truncate text-[14px] font-medium tracking-[-0.015em] text-[#F8FAFC]">
                          {device.name}
                        </p>
                        {device.isCharging && (
                          <IconZap className="h-3.5 w-3.5 shrink-0 text-[#34D399]" />
                        )}
                      </div>
                      <p className="text-[12px] text-[#949BA8]">
                        {device.source === "laptop"
                          ? device.isCharging
                            ? "AC Charging"
                            : eta ?? "On Battery"
                          : device.source === "bluetoothLe"
                            ? "Bluetooth LE"
                            : "Bluetooth"}
                      </p>
                    </div>
                  </div>

                  <span className="text-[13.5px] font-semibold tracking-[-0.015em] text-[#F8FAFC] tabular-nums">
                    {device.percentage}%
                  </span>
                </div>

                <div className="recessed-well mt-1.5 h-[3px] w-full overflow-hidden rounded-full">
                  <motion.div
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
