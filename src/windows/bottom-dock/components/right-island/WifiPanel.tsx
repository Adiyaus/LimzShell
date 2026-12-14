import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion, type Transition } from "framer-motion";
import {
  IconArrowLeft,
  IconExternalLink,
  IconLock,
  IconRefresh,
  IconWifi,
  IconWifiOff,
} from "@/components/icons/ShellIcons";
import type { QuickControlsState, WifiNetwork } from "@/types/ipc";
import { PillSwitch } from "../../MorphingIslandShell";

interface WifiPanelProps {
  controls: QuickControlsState;
  wifiNotice: string | null;
  indicatorTransition: Transition;
  onSetWifiNotice: (notice: string | null) => void;
  onBack: () => void;
  onToggleWifi: (onEnabledScan?: () => void) => void;
  onUpdateControls: (updater: (prev: QuickControlsState) => QuickControlsState) => void;
  onRefreshControls?: () => void;
  onOpenSettings: (uri: string) => void;
}

export function WifiPanel({
  controls,
  wifiNotice,
  indicatorTransition,
  onSetWifiNotice,
  onBack,
  onToggleWifi,
  onUpdateControls,
  onRefreshControls,
  onOpenSettings,
}: WifiPanelProps) {
  const [wifiNetworks, setWifiNetworks] = useState<WifiNetwork[]>([]);
  const [loadingWifi, setLoadingWifi] = useState(false);
  const [connectingSsid, setConnectingSsid] = useState<string | null>(null);

  const loadWifiList = useCallback(
    (triggerScan: boolean) => {
      setLoadingWifi(true);
      onSetWifiNotice(null);
      void invoke<WifiNetwork[]>("list_wifi_networks", { triggerScan })
        .then((list) => setWifiNetworks(list))
        .catch((err) => {
          setWifiNetworks([]);
          onSetWifiNotice(typeof err === "string" ? err : "Unable to scan Wi-Fi");
        })
        .finally(() => setLoadingWifi(false));
    },
    [onSetWifiNotice],
  );

  useEffect(() => {
    if (controls.wifiEnabled) {
      loadWifiList(false);
    }
  }, [controls.wifiEnabled, loadWifiList]);

  const handleConnectWifi = (net: WifiNetwork) => {
    onSetWifiNotice(null);
    setConnectingSsid(net.ssid);
    void invoke("connect_wifi", { ssid: net.ssid })
      .then(() => {
        onUpdateControls((prev) => ({
          ...prev,
          wifiConnected: true,
          networkLabel: net.ssid,
        }));
        window.setTimeout(() => {
          onRefreshControls?.();
          loadWifiList(false);
        }, 650);
      })
      .catch((err) => {
        onSetWifiNotice(
          typeof err === "string"
            ? err
            : `Cannot connect to ${net.ssid}. Try More Settings.`,
        );
      })
      .finally(() => setConnectingSsid(null));
  };

  const handleDisconnectWifi = () => {
    onSetWifiNotice(null);
    void invoke("disconnect_wifi")
      .then(() => {
        onUpdateControls((prev) => ({
          ...prev,
          wifiConnected: false,
          networkLabel: "Disconnected",
        }));
        window.setTimeout(() => {
          onRefreshControls?.();
          loadWifiList(false);
        }, 350);
      })
      .catch((err) => {
        onSetWifiNotice(typeof err === "string" ? err : "Disconnect failed");
      });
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
            Wi-Fi
          </span>
        </div>

        <div className="flex items-center gap-2">
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => loadWifiList(true)}
            disabled={loadingWifi || !controls.wifiEnabled}
            title="Refresh Wi-Fi list"
            aria-label="Refresh Wi-Fi list"
            className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-40"
          >
            <IconRefresh className={`h-4 w-4 ${loadingWifi ? "animate-spin" : ""}`} />
          </motion.button>
          <PillSwitch
            checked={controls.wifiEnabled}
            onToggle={() => onToggleWifi(() => loadWifiList(true))}
            ariaLabel="Toggle Wi-Fi"
          />
        </div>
      </div>

      {!controls.wifiEnabled ? (
        <div className="border-t border-white/[0.065] py-5 text-center">
          <IconWifiOff className="mx-auto mb-2 h-6 w-6 text-[#949BA8]" />
          <p className="text-[13.5px] font-medium text-[#F8FAFC]">Wi-Fi is off</p>
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onToggleWifi(() => loadWifiList(true))}
            className="oled-interactive mt-3 rounded-[10px] px-3.5 py-1.5 text-[12.5px] font-medium text-[#F8FAFC]"
          >
            Turn On Wi-Fi
          </motion.button>
        </div>
      ) : (
        <div className="pill-scroll flex max-h-[196px] flex-col divide-y divide-white/[0.05] overflow-y-auto border-t border-white/[0.065] pr-0.5">
          {loadingWifi && wifiNetworks.length === 0 ? (
            <p className="py-5 text-center text-[13px] text-[#949BA8]">
              Scanning nearby networks...
            </p>
          ) : wifiNetworks.length === 0 ? (
            <p className="py-5 text-center text-[13px] text-[#949BA8]">
              No Wi-Fi networks detected
            </p>
          ) : (
            wifiNetworks.map((net) => {
              const isBusy = connectingSsid === net.ssid;
              return (
                <div
                  key={net.ssid}
                  className={`group ui-transition relative flex items-center justify-between gap-2 rounded-[10px] py-2 pr-2 pl-3.5 ${
                    net.isConnected ? "surface-selected" : "hover:bg-white/[0.055]"
                  }`}
                >
                  {net.isConnected && (
                    <motion.span
                      layoutId="wifi-active-row-bar"
                      transition={indicatorTransition}
                      aria-hidden="true"
                      className="active-indicator-v absolute top-2 bottom-2 left-1"
                    />
                  )}
                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() =>
                      net.isConnected ? handleDisconnectWifi() : handleConnectWifi(net)
                    }
                    className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                  >
                    <IconWifi
                      active={net.isConnected}
                      className={`h-[18px] w-[18px] shrink-0 ${
                        net.isConnected
                          ? "text-[#F8FAFC]"
                          : net.signalQuality >= 60
                            ? "text-[#CBD5E1]"
                            : "text-[#949BA8]"
                      }`}
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span
                          className={`truncate text-[13.5px] font-medium ${
                            net.isConnected ? "text-[#F8FAFC]" : "text-[#CBD5E1]"
                          }`}
                        >
                          {net.ssid}
                        </span>
                        {net.isSecured && (
                          <IconLock className="h-3 w-3 shrink-0 text-[#949BA8]" />
                        )}
                      </div>
                      <p className="text-[12px] text-[#949BA8] tabular-nums">
                        {net.securityLabel} · {net.signalQuality}%
                        {net.hasProfile && !net.isConnected ? " · Saved" : ""}
                      </p>
                    </div>
                  </button>

                  {net.isConnected ? (
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={handleDisconnectWifi}
                      title="Disconnect Wi-Fi"
                      className="ui-transition shrink-0 rounded-[8px] px-2.5 py-1 text-[12px] font-medium text-[#34D399] hover:bg-[#F87171]/12 hover:text-[#F87171]"
                    >
                      Connected
                    </motion.button>
                  ) : (
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      disabled={isBusy}
                      onClick={() => handleConnectWifi(net)}
                      className="oled-interactive shrink-0 rounded-[8px] px-2.5 py-1 text-[12px] font-medium text-[#F8FAFC] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 disabled:opacity-45"
                    >
                      {isBusy ? "..." : "Connect"}
                    </motion.button>
                  )}
                </div>
              );
            })
          )}
        </div>
      )}

      {wifiNotice && (
        <p className="mt-1.5 text-[12px] text-[#FBBF24]">{wifiNotice}</p>
      )}

      <div className="mt-2.5 flex items-center justify-between border-t border-white/[0.065] pt-2.5">
        <span className="text-[12px] text-[#949BA8] tabular-nums">
          {wifiNetworks.length > 0 ? `${wifiNetworks.length} networks` : "WLAN"}
        </span>
        <button
          type="button"
          onClick={() => onOpenSettings("ms-settings:network-wifi")}
          className="ui-transition flex items-center gap-1 text-[12px] text-[#949BA8] hover:text-[#F8FAFC]"
        >
          <span>More Settings</span>
          <IconExternalLink className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
