import { useCallback, useEffect, useMemo, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  applyDeviceConfig,
  discoverDeviceByIp,
  discoverDevices,
  exportConfigFile,
  factoryResetDevice,
  importConfigFile,
  listInterfaces,
  openWebConfig,
  readDeviceConfig,
} from "./api";
import {
  type BasicInfo,
  type BasicSettings,
  type DiscoveredDevice,
  type DisplayHoldTime,
  type DmxHoldTime,
  type DmxPortConfig,
  type IpMode,
  type MergeMode,
  type NetworkInterfaceInfo,
  type NodeASettings,
  type PortMode,
  formatDeviceType,
  formatMac,
  formatUniverseSubNet,
  isValidIpv4,
} from "./types";

interface LogEntry {
  id: number;
  time: string;
  level: "info" | "success" | "error";
  message: string;
}

type EditorTab = "basic" | "ports";

const DMX_HOLD_OPTIONS: { value: DmxHoldTime; label: string }[] = [
  { value: "Forever", label: "Forever" },
  { value: "Minutes10", label: "10 minutes" },
  { value: "Minutes5", label: "5 minutes" },
  { value: "Seconds60", label: "60 seconds" },
  { value: "Seconds30", label: "30 seconds" },
  { value: "Seconds10", label: "10 seconds" },
  { value: "Off", label: "Off" },
];

const DISPLAY_HOLD_OPTIONS: { value: DisplayHoldTime; label: string }[] = [
  { value: "AlwaysOn", label: "Always On" },
  { value: "Seconds10", label: "10 seconds" },
  { value: "Seconds30", label: "30 seconds" },
  { value: "Minutes1", label: "1 minute" },
  { value: "Minutes2", label: "2 minutes" },
];

const IP_MODE_OPTIONS: { value: IpMode; label: string }[] = [
  { value: "Auto2x", label: "2.x.x.x (Auto)" },
  { value: "Auto10x", label: "10.x.x.x (Auto)" },
  { value: "Dhcp", label: "DHCP" },
  { value: "Custom", label: "Custom IP" },
];

const PORT_MODE_OPTIONS: { value: PortMode; label: string }[] = [
  { value: "Output", label: "Output" },
  { value: "Input", label: "Input" },
];

const MERGE_OPTIONS: { value: MergeMode; label: string }[] = [
  { value: "Off", label: "OFF" },
  { value: "Htp", label: "HTP" },
  { value: "Ltp", label: "LTP" },
  { value: "Backup", label: "Backup" },
];

function nowTime(): string {
  const d = new Date();
  return d.toTimeString().slice(0, 8);
}

function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value));
}

export default function App() {
  const [interfaces, setInterfaces] = useState<NetworkInterfaceInfo[]>([]);
  const [selectedIface, setSelectedIface] = useState<string>("");
  const [devices, setDevices] = useState<DiscoveredDevice[]>([]);
  const [selectedMac, setSelectedMac] = useState<string | null>(null);

  const [ipQuery, setIpQuery] = useState("");
  const [showIpPrompt, setShowIpPrompt] = useState(false);

  const [searching, setSearching] = useState(false);
  const [loadingConfig, setLoadingConfig] = useState(false);
  const [applying, setApplying] = useState(false);

  const [activeTab, setActiveTab] = useState<EditorTab>("basic");
  const [basicInfo, setBasicInfo] = useState<BasicInfo | null>(null);
  const [origBasic, setOrigBasic] = useState<BasicSettings | null>(null);
  const [draftBasic, setDraftBasic] = useState<BasicSettings | null>(null);
  const [origNodeA, setOrigNodeA] = useState<NodeASettings | null>(null);
  const [draftNodeA, setDraftNodeA] = useState<NodeASettings | null>(null);

  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [logsOpen, setLogsOpen] = useState(true);
  const [confirmReset, setConfirmReset] = useState(false);
  const [banner, setBanner] = useState<{ level: "info" | "success" | "error"; text: string } | null>(
    null
  );

  const pushLog = useCallback((level: LogEntry["level"], message: string) => {
    setLogs((prev) => [
      { id: Date.now() + Math.random(), time: nowTime(), level, message },
      ...prev.slice(0, 99),
    ]);
  }, []);

  const refreshInterfaces = useCallback(async () => {
    try {
      const list = await listInterfaces();
      setInterfaces(list);
      pushLog("info", `Detected ${list.length} active IPv4 interface(s).`);
    } catch (err) {
      pushLog("error", `Failed to list interfaces: ${String(err)}`);
    }
  }, [pushLog]);

  useEffect(() => {
    refreshInterfaces();
  }, [refreshInterfaces]);

  const selectedDevice = useMemo(
    () => devices.find((d) => formatMac(d.identity.mac) === selectedMac) ?? null,
    [devices, selectedMac]
  );

  const loadDeviceConfig = useCallback(
    async (dev: DiscoveredDevice) => {
      setLoadingConfig(true);
      setBanner(null);
      setConfirmReset(false);
      const macStr = formatMac(dev.identity.mac);
      try {
        const ifaceToUse = selectedIface || dev.interface_name || null;
        const bundle = await readDeviceConfig(dev, ifaceToUse);
        setBasicInfo(bundle.basic_info);
        setOrigBasic(cloneJson(bundle.basic_settings));
        setDraftBasic(cloneJson(bundle.basic_settings));
        setOrigNodeA(cloneJson(bundle.node_a_settings));
        setDraftNodeA(cloneJson(bundle.node_a_settings));
        pushLog(
          "success",
          `Loaded config for ${formatDeviceType(dev.identity.device_type)} (${macStr} @ ${dev.ip}).`
        );
      } catch (err) {
        setBasicInfo(null);
        setOrigBasic(null);
        setDraftBasic(null);
        setOrigNodeA(null);
        setDraftNodeA(null);
        const msg = `Failed to read config from ${macStr}: ${String(err)}`;
        setBanner({ level: "error", text: msg });
        pushLog("error", msg);
      } finally {
        setLoadingConfig(false);
      }
    },
    [pushLog, selectedIface]
  );

  const appendDiagLogs = useCallback(
    (entries: string[]) => {
      for (const line of entries) {
        const level: LogEntry["level"] = line.startsWith("[TX ERR")
          ? "error"
          : line.startsWith("[RX")
          ? "success"
          : "info";
        pushLog(level, line);
      }
    },
    [pushLog]
  );

  const handleSearch = async () => {
    setSearching(true);
    setBanner(null);
    try {
      const iface = selectedIface || null;
      const { devices: found, logs: diagLogs } = await discoverDevices(iface, 1500);
      appendDiagLogs(diagLogs);
      setDevices(found);
      pushLog(
        found.length > 0 ? "success" : "info",
        `Broadcast search (${iface ?? "all interfaces"}) found ${found.length} device(s).`
      );
      if (found.length > 0) {
        const currentStillExists = found.find(
          (d) => formatMac(d.identity.mac) === selectedMac
        );
        const nextDev = currentStillExists ?? found[0];
        setSelectedMac(formatMac(nextDev.identity.mac));
        await loadDeviceConfig(nextDev);
      } else {
        setSelectedMac(null);
        setBasicInfo(null);
        setOrigBasic(null);
        setDraftBasic(null);
        setOrigNodeA(null);
        setDraftNodeA(null);
      }
    } catch (err) {
      const msg = `Search failed: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    } finally {
      setSearching(false);
    }
  };

  const handleIpSearch = async () => {
    const trimmed = ipQuery.trim();
    if (!isValidIpv4(trimmed)) {
      setBanner({ level: "error", text: `Invalid IPv4 address: "${trimmed}"` });
      return;
    }
    setSearching(true);
    setBanner(null);
    try {
      const iface = selectedIface || null;
      const { device: dev, logs: diagLogs } = await discoverDeviceByIp(trimmed, iface, 1500);
      appendDiagLogs(diagLogs);
      if (!dev) {
        const msg = `No device responded at ${trimmed}.`;
        setBanner({ level: "info", text: msg });
        pushLog("info", msg);
        return;
      }
      const mac = formatMac(dev.identity.mac);
      setDevices((prev) => {
        const without = prev.filter((d) => formatMac(d.identity.mac) !== mac);
        return [...without, dev];
      });
      setSelectedMac(mac);
      setShowIpPrompt(false);
      pushLog("success", `IP search found ${formatDeviceType(dev.identity.device_type)} at ${dev.ip}.`);
      await loadDeviceConfig(dev);
    } catch (err) {
      const msg = `IP search failed: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    } finally {
      setSearching(false);
    }
  };

  const handleClear = () => {
    setDevices([]);
    setSelectedMac(null);
    setBasicInfo(null);
    setOrigBasic(null);
    setDraftBasic(null);
    setOrigNodeA(null);
    setDraftNodeA(null);
    setBanner(null);
    setConfirmReset(false);
    pushLog("info", "Cleared device list.");
  };

  const basicDirty = useMemo(
    () => JSON.stringify(origBasic) !== JSON.stringify(draftBasic),
    [origBasic, draftBasic]
  );

  const nodeADirty = useMemo(
    () => JSON.stringify(origNodeA) !== JSON.stringify(draftNodeA),
    [origNodeA, draftNodeA]
  );

  const isDirty = basicDirty || nodeADirty;

  const validationError = useMemo(() => {
    if (!draftBasic || !draftNodeA) return null;
    if (draftBasic.device_name.trim().length === 0) {
      return "Device name cannot be empty.";
    }
    if (draftBasic.ip_mode === "Custom") {
      if (!isValidIpv4(draftBasic.custom_ip)) return "Custom IP is invalid.";
      if (!isValidIpv4(draftBasic.custom_subnet_mask)) return "Custom Subnet Mask is invalid.";
      if (!isValidIpv4(draftBasic.custom_gateway)) return "Custom Gateway is invalid.";
    }
    for (let i = 0; i < draftNodeA.ports.length; i++) {
      const p = draftNodeA.ports[i];
      if (!Number.isInteger(p.universe) || p.universe < 0 || p.universe > 255) {
        return `DMX ${i + 1}: Universe must be 0–255.`;
      }
      if (!Number.isInteger(p.frame_rate) || p.frame_rate < 10 || p.frame_rate > 40) {
        return `DMX ${i + 1}: Frame Rate must be 10–40 Hz.`;
      }
      if (p.unicast_enabled && !isValidIpv4(p.unicast_ip)) {
        return `DMX ${i + 1}: Unicast IP is invalid.`;
      }
    }
    return null;
  }, [draftBasic, draftNodeA]);

  const handleApply = async () => {
    if (!selectedDevice || !draftBasic || !draftNodeA || validationError) return;
    setApplying(true);
    setBanner(null);
    const mac = formatMac(selectedDevice.identity.mac);
    try {
      const iface = selectedIface || selectedDevice.interface_name || null;
      await applyDeviceConfig({
        identity: selectedDevice.identity,
        targetIp: selectedDevice.ip,
        ifaceName: iface,
        basicSettings: basicDirty ? draftBasic : null,
        nodeASettings: nodeADirty ? draftNodeA : null,
      });
      setOrigBasic(cloneJson(draftBasic));
      setOrigNodeA(cloneJson(draftNodeA));
      const msg = `Applied settings & committed reboot on ${mac}. Device may take a few seconds to come back if IP changed.`;
      setBanner({ level: "success", text: msg });
      pushLog("success", msg);
    } catch (err) {
      const msg = `Failed to apply settings: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    } finally {
      setApplying(false);
    }
  };

  const handleFactoryReset = async () => {
    if (!selectedDevice) return;
    setApplying(true);
    setConfirmReset(false);
    setBanner(null);
    const mac = formatMac(selectedDevice.identity.mac);
    try {
      const iface = selectedIface || selectedDevice.interface_name || null;
      await factoryResetDevice(selectedDevice.identity, selectedDevice.ip, iface);
      const msg = `Factory reset sent to ${mac}. Re-search after device reboots.`;
      setBanner({ level: "success", text: msg });
      pushLog("success", msg);
    } catch (err) {
      const msg = `Factory reset failed: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    } finally {
      setApplying(false);
    }
  };

  const handleExport = async () => {
    if (!selectedDevice || !draftBasic || !draftNodeA) return;
    try {
      const filePath = await save({
        defaultPath: `${draftBasic.device_name || "artnet-node"}.json`,
        filters: [{ name: "ArtNet Config JSON", extensions: ["json"] }],
      });
      if (!filePath) return;
      await exportConfigFile(filePath, {
        format_version: 1,
        device_type: formatDeviceType(selectedDevice.identity.device_type),
        basic_settings: draftBasic,
        node_a_settings: draftNodeA,
      });
      const msg = `Exported configuration to ${filePath}.`;
      setBanner({ level: "success", text: msg });
      pushLog("success", msg);
    } catch (err) {
      const msg = `Export failed: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    }
  };

  const handleImport = async () => {
    if (!selectedDevice || !draftBasic || !draftNodeA) return;
    try {
      const filePath = await open({
        multiple: false,
        filters: [{ name: "ArtNet Config JSON", extensions: ["json"] }],
      });
      if (!filePath || typeof filePath !== "string") return;
      const imported = await importConfigFile(filePath);
      setDraftBasic((prev) =>
        prev
          ? {
              ...imported.basic_settings,
              // Keep active read-only network fields & hardware-reserved bytes from live device
              reserved_22: prev.reserved_22,
              active_ip: prev.active_ip,
              active_subnet_mask: prev.active_subnet_mask,
              active_gateway: prev.active_gateway,
              node_b_active_net: prev.node_b_active_net,
              trailing_padding: prev.trailing_padding,
            }
          : imported.basic_settings
      );
      setDraftNodeA((prev) =>
        prev
          ? {
              ...imported.node_a_settings,
              trailing: prev.trailing,
            }
          : imported.node_a_settings
      );
      const msg = `Loaded configuration from ${filePath} into editor. Click Apply to write to device.`;
      setBanner({ level: "info", text: msg });
      pushLog("info", msg);
    } catch (err) {
      const msg = `Import failed: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    }
  };

  const handleOpenWeb = async () => {
    if (!selectedDevice) return;
    try {
      await openWebConfig(selectedDevice.ip);
      pushLog("info", `Opened http://${selectedDevice.ip} in default browser.`);
    } catch (err) {
      const msg = `Failed to open browser: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    }
  };

  const updatePort = (idx: number, patch: Partial<DmxPortConfig>) => {
    setDraftNodeA((prev) => {
      if (!prev) return prev;
      const nextPorts = prev.ports.map((p, i) => (i === idx ? { ...p, ...patch } : p));
      return { ...prev, ports: nextPorts };
    });
  };

  return (
    <div className="app-shell">
      {/* Top Toolbar */}
      <header className="toolbar">
        <div className="toolbar-group">
          <label className="iface-select-wrap" title="Target Network Interface">
            <span className="toolbar-label">NIC</span>
            <select
              value={selectedIface}
              onChange={(e) => setSelectedIface(e.target.value)}
              disabled={searching}
            >
              <option value="">All Interfaces</option>
              {interfaces.map((i) => (
                <option key={i.name} value={i.name}>
                  {i.name} ({i.ipv4})
                </option>
              ))}
            </select>
          </label>
          <button
            className="btn btn-icon"
            onClick={refreshInterfaces}
            disabled={searching}
            title="Refresh network interfaces"
          >
            ↻
          </button>
        </div>

        <div className="toolbar-group">
          <button className="btn btn-primary" onClick={handleSearch} disabled={searching}>
            {searching ? "Searching..." : "Search"}
          </button>
          <button
            className="btn"
            onClick={() => setShowIpPrompt((v) => !v)}
            disabled={searching}
          >
            IP Search
          </button>
          <button className="btn" onClick={handleClear} disabled={devices.length === 0}>
            Clear
          </button>
        </div>

        <div className="toolbar-spacer" />

        <div className="toolbar-group">
          <button
            className="btn"
            onClick={handleImport}
            disabled={!selectedDevice || !draftBasic}
            title="Load settings from JSON into editor"
          >
            Import
          </button>
          <button
            className="btn"
            onClick={handleExport}
            disabled={!selectedDevice || !draftBasic}
            title="Save current settings to JSON"
          >
            Export
          </button>
          <button
            className="btn"
            onClick={handleOpenWeb}
            disabled={!selectedDevice}
            title="Open device built-in Web Config page"
          >
            Web Config ↗
          </button>
        </div>
      </header>

      {showIpPrompt && (
        <div className="ip-search-bar">
          <span className="toolbar-label">Direct IP Probe:</span>
          <input
            type="text"
            className="input mono"
            placeholder="e.g. 2.100.10.1"
            value={ipQuery}
            onChange={(e) => setIpQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") handleIpSearch();
            }}
          />
          <button className="btn btn-primary" onClick={handleIpSearch} disabled={searching}>
            Probe
          </button>
          <button className="btn" onClick={() => setShowIpPrompt(false)}>
            Cancel
          </button>
        </div>
      )}

      {/* Main Split View */}
      <main className="main-split">
        {/* Left: Device List */}
        <aside className="sidebar">
          <div className="pane-header">
            <span>Devices</span>
            <span className="badge">{devices.length}</span>
          </div>

          {devices.length === 0 ? (
            <div className="empty-state">
              <p className="empty-title">No devices found</p>
              <p className="empty-sub">
                Select your Ethernet adapter (or All Interfaces) and click <strong>Search</strong>.
              </p>
            </div>
          ) : (
            <ul className="device-list">
              {devices.map((dev) => {
                const mac = formatMac(dev.identity.mac);
                const active = mac === selectedMac;
                return (
                  <li key={mac}>
                    <button
                      className={`device-item ${active ? "active" : ""}`}
                      onClick={() => {
                        setSelectedMac(mac);
                        loadDeviceConfig(dev);
                      }}
                    >
                      <div className="device-item-top">
                        <span className="device-type">
                          {formatDeviceType(dev.identity.device_type)}
                        </span>
                        {dev.interface_name && (
                          <span className="iface-pill">{dev.interface_name}</span>
                        )}
                      </div>
                      <div className="device-item-ip mono">{dev.ip}</div>
                      <div className="device-item-mac mono">{mac}</div>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </aside>

        {/* Right: Inspector & Editor */}
        <section className="editor-pane">
          {banner && (
            <div className={`banner banner-${banner.level}`}>
              <span>{banner.text}</span>
              <button className="banner-close" onClick={() => setBanner(null)}>
                ×
              </button>
            </div>
          )}

          {!selectedDevice ? (
            <div className="empty-state large">
              <p className="empty-title">Select a device to inspect & configure</p>
              <p className="empty-sub">
                Supports ArtNet-DMX4 network settings, hold timers, and 4-port DMX/Universe options.
              </p>
            </div>
          ) : loadingConfig ? (
            <div className="empty-state large">
              <p className="empty-title">Reading configuration from {selectedDevice.ip}...</p>
            </div>
          ) : !basicInfo || !draftBasic || !draftNodeA ? (
            <div className="empty-state large">
              <p className="empty-title">Unable to load device configuration</p>
              <button className="btn btn-primary" onClick={() => loadDeviceConfig(selectedDevice)}>
                Retry
              </button>
            </div>
          ) : (
            <div className="editor-content">
              {/* Basic Info Card */}
              <div className="info-card">
                <div className="info-card-title">
                  <div>
                    <h2>{formatDeviceType(selectedDevice.identity.device_type)}</h2>
                    <span className="mono sub-id">
                      MAC {formatMac(selectedDevice.identity.mac)} · IP {selectedDevice.ip}
                    </span>
                  </div>
                  {isDirty && <span className="dirty-pill">Unsaved Changes</span>}
                </div>
                <div className="info-grid">
                  <div>
                    <span className="info-label">Module</span>
                    <span className="info-value">{basicInfo.module_name || "-"}</span>
                  </div>
                  <div>
                    <span className="info-label">Hardware</span>
                    <span className="info-value">{basicInfo.hardware_version || "-"}</span>
                  </div>
                  <div>
                    <span className="info-label">Firmware</span>
                    <span className="info-value">{basicInfo.firmware_version || "-"}</span>
                  </div>
                  <div>
                    <span className="info-label">Serial No.</span>
                    <span className="info-value mono">{basicInfo.serial_number}</span>
                  </div>
                  <div>
                    <span className="info-label">NodeA MAC</span>
                    <span className="info-value mono">{formatMac(basicInfo.node_a_mac, "-")}</span>
                  </div>
                </div>
              </div>

              {/* Tab Switcher */}
              <div className="tabs">
                <button
                  className={`tab ${activeTab === "basic" ? "active" : ""}`}
                  onClick={() => setActiveTab("basic")}
                >
                  Basic Settings
                </button>
                <button
                  className={`tab ${activeTab === "ports" ? "active" : ""}`}
                  onClick={() => setActiveTab("ports")}
                >
                  DMX Ports (NodeA 1–4)
                </button>
              </div>

              {/* Tab Body */}
              <div className="tab-body">
                {activeTab === "basic" ? (
                  <div className="form-grid">
                    <div className="field-card">
                      <h3>General</h3>
                      <label className="field">
                        <span>Device Name</span>
                        <input
                          type="text"
                          className="input"
                          maxLength={31}
                          value={draftBasic.device_name}
                          onChange={(e) =>
                            setDraftBasic({ ...draftBasic, device_name: e.target.value })
                          }
                        />
                      </label>
                      <label className="field">
                        <span>DMX Hold Time</span>
                        <select
                          className="input"
                          value={draftBasic.dmx_hold_time}
                          onChange={(e) =>
                            setDraftBasic({
                              ...draftBasic,
                              dmx_hold_time: e.target.value as DmxHoldTime,
                            })
                          }
                        >
                          {DMX_HOLD_OPTIONS.map((o) => (
                            <option key={o.value} value={o.value}>
                              {o.label}
                            </option>
                          ))}
                        </select>
                      </label>
                      <label className="field">
                        <span>Display Hold Time</span>
                        <select
                          className="input"
                          value={draftBasic.display_hold_time}
                          onChange={(e) =>
                            setDraftBasic({
                              ...draftBasic,
                              display_hold_time: e.target.value as DisplayHoldTime,
                            })
                          }
                        >
                          {DISPLAY_HOLD_OPTIONS.map((o) => (
                            <option key={o.value} value={o.value}>
                              {o.label}
                            </option>
                          ))}
                        </select>
                      </label>
                    </div>

                    <div className="field-card">
                      <h3>Network (NodeA)</h3>
                      <label className="field">
                        <span>IP Configuration</span>
                        <select
                          className="input"
                          value={draftBasic.ip_mode}
                          onChange={(e) =>
                            setDraftBasic({
                              ...draftBasic,
                              ip_mode: e.target.value as IpMode,
                            })
                          }
                        >
                          {IP_MODE_OPTIONS.map((o) => (
                            <option key={o.value} value={o.value}>
                              {o.label}
                            </option>
                          ))}
                        </select>
                      </label>

                      <div className="active-net-box">
                        <span className="info-label">Current Active Network</span>
                        <span className="mono">
                          {draftBasic.active_ip} / {draftBasic.active_subnet_mask} (GW{" "}
                          {draftBasic.active_gateway})
                        </span>
                      </div>

                      <label className="field">
                        <span>Custom IP</span>
                        <input
                          type="text"
                          className="input mono"
                          disabled={draftBasic.ip_mode !== "Custom"}
                          value={draftBasic.custom_ip}
                          onChange={(e) =>
                            setDraftBasic({ ...draftBasic, custom_ip: e.target.value })
                          }
                        />
                      </label>
                      <label className="field">
                        <span>Subnet Mask</span>
                        <input
                          type="text"
                          className="input mono"
                          disabled={draftBasic.ip_mode !== "Custom"}
                          value={draftBasic.custom_subnet_mask}
                          onChange={(e) =>
                            setDraftBasic({ ...draftBasic, custom_subnet_mask: e.target.value })
                          }
                        />
                      </label>
                      <label className="field">
                        <span>Gateway</span>
                        <input
                          type="text"
                          className="input mono"
                          disabled={draftBasic.ip_mode !== "Custom"}
                          value={draftBasic.custom_gateway}
                          onChange={(e) =>
                            setDraftBasic({ ...draftBasic, custom_gateway: e.target.value })
                          }
                        />
                      </label>
                    </div>
                  </div>
                ) : (
                  <div className="ports-grid">
                    {draftNodeA.ports.map((port, idx) => (
                      <div className="port-card" key={idx}>
                        <div className="port-card-header">
                          <span className="port-title">DMX {idx + 1}</span>
                          <span className="mono port-universe-tag">
                            UNIVERSE = {port.universe} ({formatUniverseSubNet(port.universe)})
                          </span>
                        </div>

                        <div className="port-fields">
                          <label className="field-inline">
                            <span>Mode</span>
                            <select
                              className="input"
                              value={port.mode}
                              onChange={(e) =>
                                updatePort(idx, { mode: e.target.value as PortMode })
                              }
                            >
                              {PORT_MODE_OPTIONS.map((o) => (
                                <option key={o.value} value={o.value}>
                                  {o.label}
                                </option>
                              ))}
                            </select>
                          </label>

                          <label className="field-inline">
                            <span>Universe (0–255)</span>
                            <input
                              type="number"
                              min={0}
                              max={255}
                              className="input mono"
                              value={port.universe}
                              onChange={(e) =>
                                updatePort(idx, {
                                  universe: Math.max(0, Math.min(255, Number(e.target.value) || 0)),
                                })
                              }
                            />
                          </label>

                          <label className="field-inline">
                            <span>Merge</span>
                            <select
                              className="input"
                              value={port.merge}
                              onChange={(e) =>
                                updatePort(idx, { merge: e.target.value as MergeMode })
                              }
                            >
                              {MERGE_OPTIONS.map((o) => (
                                <option key={o.value} value={o.value}>
                                  {o.label}
                                </option>
                              ))}
                            </select>
                          </label>

                          <label className="field-inline">
                            <span>Frame Rate (10–40 Hz)</span>
                            <input
                              type="number"
                              min={10}
                              max={40}
                              className="input mono"
                              value={port.frame_rate}
                              onChange={(e) =>
                                updatePort(idx, {
                                  frame_rate: Number(e.target.value) || 10,
                                })
                              }
                            />
                          </label>

                          <div className="field-inline">
                            <label className="checkbox-label">
                              <input
                                type="checkbox"
                                checked={port.unicast_enabled}
                                onChange={(e) =>
                                  updatePort(idx, { unicast_enabled: e.target.checked })
                                }
                              />
                              <span>Unicast IP</span>
                            </label>
                            <input
                              type="text"
                              className="input mono"
                              disabled={!port.unicast_enabled}
                              value={port.unicast_ip}
                              onChange={(e) => updatePort(idx, { unicast_ip: e.target.value })}
                            />
                          </div>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              {/* Footer Actions */}
              <footer className="editor-footer">
                <div className="footer-left">
                  {confirmReset ? (
                    <div className="reset-confirm">
                      <span>Reset device to factory defaults?</span>
                      <button
                        className="btn btn-danger"
                        onClick={handleFactoryReset}
                        disabled={applying}
                      >
                        Confirm Reset
                      </button>
                      <button className="btn" onClick={() => setConfirmReset(false)}>
                        Cancel
                      </button>
                    </div>
                  ) : (
                    <button
                      className="btn btn-danger-outline"
                      onClick={() => setConfirmReset(true)}
                      disabled={applying}
                    >
                      Factory Reset
                    </button>
                  )}
                </div>

                <div className="footer-right">
                  {validationError && <span className="validation-err">{validationError}</span>}
                  <button
                    className="btn"
                    onClick={() => loadDeviceConfig(selectedDevice)}
                    disabled={applying || loadingConfig}
                  >
                    Reload
                  </button>
                  <button
                    className="btn btn-primary"
                    onClick={handleApply}
                    disabled={!isDirty || Boolean(validationError) || applying}
                  >
                    {applying ? "Applying..." : "Apply & Commit"}
                  </button>
                </div>
              </footer>
            </div>
          )}
        </section>
      </main>

      {/* Bottom Activity Log */}
      <section className="log-panel">
        <button className="log-toggle" onClick={() => setLogsOpen((v) => !v)}>
          <span>Activity Log ({logs.length})</span>
          <span>{logsOpen ? "▾" : "▸"}</span>
        </button>
        {logsOpen && (
          <div className="log-list mono">
            {logs.length === 0 ? (
              <div className="log-empty">Ready.</div>
            ) : (
              logs.map((entry) => (
                <div key={entry.id} className={`log-item log-${entry.level}`}>
                  <span className="log-time">{entry.time}</span>
                  <span>{entry.message}</span>
                </div>
              ))
            )}
          </div>
        )}
      </section>
    </div>
  );
}
