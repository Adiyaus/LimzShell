import { motion } from "framer-motion";
import {
  BatteryCharging,
  Bluetooth,
  Gamepad2,
  Headphones,
  Keyboard,
  Laptop,
  Mouse,
  RefreshCw,
  Zap,
} from "lucide-react";
import type { BatteryDevice } from "@/types/ipc";
import { formatEtaMinutes, getBatteryColorClass } from "./topPillHelpers";

interface BatteryViewProps {
  devices: BatteryDevice[];
  onRefresh: () => void;
}

const MICRO_SPRING = {
  type: "spring",
  stiffness: 520,
  damping: 26,
  mass: 0.6,
} as const;

function DeviceIcon({ device }: { device: BatteryDevice }) {
  if (device.source === "laptop") {
    return device.isCharging ? (
      <BatteryCharging className="h-4 w-4 text-emerald-300" />
    ) : (
      <Laptop className="h-4 w-4 text-sky-300" />
    );
  }
  const lower = device.name.toLowerCase();
  if (lower.includes("mouse")) {
    return <Mouse className="h-4 w-4 text-sky-300" />;
  }
  if (lower.includes("keyboard") || lower.includes("keychron")) {
    return <Keyboard className="h-4 w-4 text-indigo-300" />;
  }
  if (lower.includes("controller") || lower.includes("xbox") || lower.includes("dualsense")) {
    return <Gamepad2 className="h-4 w-4 text-purple-300" />;
  }
  if (
    lower.includes("buds") ||
    lower.includes("pods") ||
    lower.includes("wh-") ||
    lower.includes("wf-") ||
    lower.includes("head") ||
    lower.includes("audio")
  ) {
    return <Headphones className="h-4 w-4 text-emerald-300" />;
  }
  return <Bluetooth className="h-4 w-4 text-sky-300" />;
}

export function BatteryView({ devices, onRefresh }: BatteryViewProps) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between px-0.5">
        <span className="text-[10.5px] font-medium text-white/50">
          Power &amp; Bluetooth ({devices.length})
        </span>
        <motion.button
          type="button"
          onClick={onRefresh}
          whileHover={{ scale: 1.04 }}
          whileTap={{ scale: 0.94 }}
          transition={MICRO_SPRING}
          title="Refresh battery devices"
          aria-label="Refresh battery devices"
          className="flex cursor-pointer items-center gap-1 rounded-full border border-white/10 bg-[#1A1A1E] px-2 py-0.5 text-[10px] font-medium text-white/75 hover:border-white/20 hover:text-white"
        >
          <RefreshCw className="h-2.5 w-2.5" />
          <span>Scan</span>
        </motion.button>
      </div>

      {devices.length === 0 ? (
        <div className="rounded-2xl border border-white/10 bg-[#121215] px-3 py-4 text-center">
          <p className="text-[11px] font-medium text-white/80">No Battery Sensors Found</p>
          <p className="mt-0.5 text-[10px] text-white/45">
            Desktop power or no Bluetooth battery devices connected
          </p>
        </div>
      ) : (
        <div
          data-pill-scrollable="true"
          className="pill-scroll flex max-h-[108px] flex-col gap-1.5 overflow-y-auto pr-0.5"
        >
          {devices.map((device) => {
            const eta = formatEtaMinutes(device.estimatedMinutesRemaining);
            const barClass = getBatteryColorClass(device.percentage, device.isCharging);

            return (
              <div
                key={device.id}
                className="rounded-xl border border-white/10 bg-[#121215] px-2.5 py-2"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-2">
                    <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-[#1A1A1E]">
                      <DeviceIcon device={device} />
                    </div>
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <p className="truncate text-[11px] font-medium text-white/92">
                          {device.name}
                        </p>
                        {device.isCharging && (
                          <Zap className="h-3 w-3 shrink-0 fill-emerald-300 text-emerald-300" />
                        )}
                      </div>
                      <p className="text-[10px] text-white/45">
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

                  <span className="text-xs font-semibold text-white/95 tabular-nums">
                    {device.percentage}%
                  </span>
                </div>

                <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[#1A1A1E]">
                  <div
                    className={`h-full w-full origin-left rounded-full transition-transform duration-300 ease-out ${barClass}`}
                    style={{
                      transform: `scaleX(${Math.min(1, Math.max(0, device.percentage / 100))})`,
                      willChange: "transform",
                    }}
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
