import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import {
  IconArrowLeft,
  IconBluetooth,
  IconBluetoothOff,
  IconExternalLink,
  IconHeadphones,
  IconLaptop,
  IconMouse,
  IconRefresh,
  IconSmartphone,
} from "@/components/icons/ShellIcons";
import type { BluetoothDeviceInfo, QuickControlsState } from "@/types/ipc";
import { PillSwitch } from "../../MorphingIslandShell";

function BtDeviceKindGlyph({ kind, isConnected }: { kind: string; isConnected: boolean }) {
  const color = isConnected
    ? "text-[var(--shell-text-primary)]"
    : "text-[var(--shell-text-secondary)]";
  switch (kind) {
    case "audio":
      return <IconHeadphones active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
    case "peripheral":
      return <IconMouse active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
    case "phone":
      return <IconSmartphone active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
    case "computer":
      return <IconLaptop active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
    default:
      return <IconBluetooth active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
  }
}

function formatBtKindLabel(kind: string): string {
  switch (kind) {
    case "audio":
      return "Audio";
    case "peripheral":
      return "Peripheral";
    case "phone":
      return "Phone";
    case "computer":
      return "PC";
    case "wearable":
      return "Wearable";
    default:
      return "Bluetooth";
  }
}

interface BluetoothPanelProps {
  controls: QuickControlsState;
  btNotice: string | null;
  onSetBtNotice: (notice: string | null) => void;
  onBack: () => void;
  onToggleBluetooth: (onEnabledLoad?: () => void) => void;
  onOpenSettings: (uri: string) => void;
}

export function BluetoothPanel({
  controls,
  btNotice,
  onSetBtNotice,
  onBack,
  onToggleBluetooth,
  onOpenSettings,
}: BluetoothPanelProps) {
  const [btDevices, setBtDevices] = useState<BluetoothDeviceInfo[]>([]);
  const [loadingBt, setLoadingBt] = useState(false);

  const loadBluetoothList = useCallback(() => {
    setLoadingBt(true);
    onSetBtNotice(null);
    void invoke<BluetoothDeviceInfo[]>("list_bluetooth_devices")
      .then((list) => setBtDevices(list))
      .catch((err) => {
        setBtDevices([]);
        onSetBtNotice(
          typeof err === "string" ? err : "Unable to query Bluetooth devices",
        );
      })
      .finally(() => setLoadingBt(false));
  }, [onSetBtNotice]);

  useEffect(() => {
    if (controls.bluetoothEnabled) {
      loadBluetoothList();
    }
  }, [controls.bluetoothEnabled, loadBluetoothList]);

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
            Bluetooth
          </span>
        </div>

        <div className="flex items-center gap-2">
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={loadBluetoothList}
            disabled={loadingBt || !controls.bluetoothEnabled}
            title="Refresh Bluetooth devices"
            aria-label="Refresh Bluetooth devices"
            className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-40"
          >
            <IconRefresh className={`h-4 w-4 ${loadingBt ? "animate-spin" : ""}`} />
          </motion.button>
          <PillSwitch
            checked={controls.bluetoothEnabled}
            onToggle={() => onToggleBluetooth(loadBluetoothList)}
            ariaLabel="Toggle Bluetooth"
          />
        </div>
      </div>

      {!controls.bluetoothEnabled ? (
        <div className="border-t border-[var(--shell-divider)] py-5 text-center">
          <IconBluetoothOff className="mx-auto mb-2 h-6 w-6 text-[var(--shell-text-secondary)]" />
          <p className="text-[13.5px] font-medium text-[var(--shell-text-primary)]">Bluetooth is off</p>
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onToggleBluetooth(loadBluetoothList)}
            className="oled-interactive mt-3 rounded-[var(--shell-radius-sm)] px-3.5 py-1.5 text-[12.5px] font-medium text-[var(--shell-text-primary)]"
          >
            Turn On Bluetooth
          </motion.button>
        </div>
      ) : (
        <div className="pill-scroll flex max-h-[196px] flex-col divide-y divide-[var(--shell-divider)] overflow-y-auto border-t border-[var(--shell-divider)] pr-0.5">
          {loadingBt && btDevices.length === 0 ? (
            <p className="py-5 text-center text-[13px] text-[var(--shell-text-secondary)]">
              Loading paired devices...
            </p>
          ) : btDevices.length === 0 ? (
            <p className="py-5 text-center text-[13px] text-[var(--shell-text-secondary)]">
              No paired Bluetooth devices
            </p>
          ) : (
            btDevices.map((dev) => (
              <div
                key={dev.id}
                className={`relative flex items-center justify-between gap-2 rounded-[var(--shell-radius-sm)] py-2 pr-2 pl-3.5 ${
                  dev.isConnected ? "surface-selected" : ""
                }`}
              >
                {dev.isConnected && (
                  <span
                    aria-hidden="true"
                    className="active-indicator-v absolute top-2 bottom-2 left-1"
                  />
                )}
                <div className="flex min-w-0 flex-1 items-center gap-2.5">
                  <BtDeviceKindGlyph
                    kind={dev.deviceKind}
                    isConnected={dev.isConnected}
                  />
                  <div className="min-w-0">
                    <p
                      className={`truncate text-[13.5px] font-medium ${
                        dev.isConnected
                          ? "text-[var(--shell-text-primary)]"
                          : "text-[var(--shell-text-body)]"
                      }`}
                    >
                      {dev.name}
                    </p>
                    <p className="text-[12px] text-[var(--shell-text-secondary)] tabular-nums">
                      {formatBtKindLabel(dev.deviceKind)}
                      {dev.batteryPercent !== null ? ` · ${dev.batteryPercent}%` : ""}
                    </p>
                  </div>
                </div>

                <span className="flex shrink-0 items-center gap-1.5 text-[12px] font-medium">
                  {dev.isConnected && (
                    <span
                      aria-hidden="true"
                      className="h-1.5 w-1.5 rounded-full bg-[var(--semantic-emerald)]"
                    />
                  )}
                  <span
                    className={
                      dev.isConnected
                        ? "text-[var(--shell-text-primary)]"
                        : "text-[var(--shell-text-secondary)]"
                    }
                  >
                    {dev.isConnected ? "Connected" : "Paired"}
                  </span>
                </span>
              </div>
            ))
          )}
        </div>
      )}

      {btNotice && <p className="mt-1.5 text-[12px] text-[var(--semantic-amber)]">{btNotice}</p>}

      <div className="mt-2.5 flex items-center justify-between border-t border-[var(--shell-divider)] pt-2.5">
        <span className="text-[12px] text-[var(--shell-text-secondary)] tabular-nums">
          {btDevices.filter((d) => d.isConnected).length} connected
        </span>
        <button
          type="button"
          onClick={() => onOpenSettings("ms-settings:bluetooth")}
          className="ui-transition flex items-center gap-1 text-[12px] text-[var(--shell-text-secondary)] hover:text-[var(--shell-text-primary)]"
        >
          <span>More Settings</span>
          <IconExternalLink className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
