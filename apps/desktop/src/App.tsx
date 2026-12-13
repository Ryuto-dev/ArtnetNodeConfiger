import { useCallback, useEffect, useMemo, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  applyDeviceConfig,
  cancelDiscovery,
  discoverDeviceByIp,
  discoverDevices,
  exportConfigFile,
  factoryResetDevice,
  importConfigFile,
  listBackups,
  listInterfaces,
  openBackupsDir,
  openWebConfig,
  readDeviceConfig,
  validateSettingsChange,
} from "./api";
import { LOCALE_STORAGE_KEY, type Locale, loadInitialLocale, translations } from "./i18n";
import {
  type BackupSummary,
  type BasicInfo,
  type BasicSettings,
  type DiscoveredDevice,
  type DisplayHoldTime,
  type DmxHoldTime,
  type DmxPortConfig,
  type ExportedConfig,
  type IpMode,
  type IpSafetyAssessment,
  type MergeMode,
  type NetworkInterfaceInfo,
  type NodeASettings,
  type PortMode,
  bytesToIpv4,
  formatDeviceType,
  formatMac,
  formatUniverseSubNet,
  hasNodeB,
  hasRdm,
  isValidIpv4,
  nodeAPortCount,
  parseIpv4Bytes,
} from "./types";

interface LogEntry {
  id: number;
  time: string;
  level: "info" | "success" | "error";
  message: string;
}

type EditorTab = "basic" | "nodeA" | "nodeB";
type DeviceStatus = "ok" | "loaded" | "error";

function nowTime(): string {
  return new Date().toTimeString().slice(0, 8);
}

function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value));
}

function formatUnixTime(secs: number): string {
  if (!secs) return "-";
  return new Date(secs * 1000).toLocaleString();
}

export default function App() {
  const demoScenario = import.meta.env.DEV
    ? new URLSearchParams(window.location.search).get("demo")
    : null;
  const [locale, setLocale] = useState<Locale>(loadInitialLocale);
  const t = translations[locale];

  useEffect(() => {
    if (demoScenario) return;
    try {
      localStorage.setItem(LOCALE_STORAGE_KEY, locale);
    } catch {
      // Ignore storage errors
    }
  }, [locale, demoScenario]);

  const [interfaces, setInterfaces] = useState<NetworkInterfaceInfo[]>([]);
  const [selectedIface, setSelectedIface] = useState<string>("");
  const [devices, setDevices] = useState<DiscoveredDevice[]>([]);
  const [deviceStatus, setDeviceStatus] = useState<Record<string, DeviceStatus>>({});
  const [selectedMac, setSelectedMac] = useState<string | null>(null);

  const [ipQuery, setIpQuery] = useState("");
  const [showIpPrompt, setShowIpPrompt] = useState(false);

  const [searching, setSearching] = useState(false);
  const [searchElapsedSec, setSearchElapsedSec] = useState(0);
  const [loadingConfig, setLoadingConfig] = useState(false);
  const [applying, setApplying] = useState(false);

  const [activeTab, setActiveTab] = useState<EditorTab>("basic");
  const [basicInfo, setBasicInfo] = useState<BasicInfo | null>(null);
  const [origBasic, setOrigBasic] = useState<BasicSettings | null>(null);
  const [draftBasic, setDraftBasic] = useState<BasicSettings | null>(null);
  const [origNodeA, setOrigNodeA] = useState<NodeASettings | null>(null);
  const [draftNodeA, setDraftNodeA] = useState<NodeASettings | null>(null);
  const [origNodeB, setOrigNodeB] = useState<NodeASettings | null>(null);
  const [draftNodeB, setDraftNodeB] = useState<NodeASettings | null>(null);

  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [logsOpen, setLogsOpen] = useState(true);
  const [banner, setBanner] = useState<{ level: "info" | "success" | "error"; text: string } | null>(
    null
  );

  // Modals
  const [ipSafetyModal, setIpSafetyModal] = useState<IpSafetyAssessment | null>(null);
  const [showResetModal, setShowResetModal] = useState(false);
  const [showBackupsModal, setShowBackupsModal] = useState(false);
  const [backupsList, setBackupsList] = useState<BackupSummary[]>([]);
  const [showAboutModal, setShowAboutModal] = useState(false);

  useEffect(() => {
    if (!searching) {
      setSearchElapsedSec(0);
      return;
    }
    const timer = setInterval(() => {
      setSearchElapsedSec((s) => s + 1);
    }, 1000);
    return () => clearInterval(timer);
  }, [searching]);

  const dmxHoldOptions: { value: DmxHoldTime; label: string }[] = [
    { value: "Forever", label: t.holdForever },
    { value: "Minutes10", label: t.hold10m },
    { value: "Minutes5", label: t.hold5m },
    { value: "Seconds60", label: t.hold60s },
    { value: "Seconds30", label: t.hold30s },
    { value: "Seconds10", label: t.hold10s },
    { value: "Off", label: t.holdOff },
  ];

  const displayHoldOptions: { value: DisplayHoldTime; label: string }[] = [
    { value: "AlwaysOn", label: t.dispAlwaysOn },
    { value: "Seconds10", label: t.disp10s },
    { value: "Seconds30", label: t.disp30s },
    { value: "Minutes1", label: t.disp1m },
    { value: "Minutes2", label: t.disp2m },
  ];

  const ipModeOptions: { value: IpMode; label: string }[] = [
    { value: "Auto2x", label: t.ipAuto2x },
    { value: "Auto10x", label: t.ipAuto10x },
    { value: "Dhcp", label: t.ipDhcp },
    { value: "Custom", label: t.ipCustom },
  ];

  const portModeOptions: { value: PortMode; label: string }[] = [
    { value: "Output", label: t.portOutput },
    { value: "Input", label: t.portInput },
  ];

  const mergeOptions: { value: MergeMode; label: string }[] = [
    { value: "Off", label: t.mergeOff },
    { value: "Htp", label: t.mergeHtp },
    { value: "Ltp", label: t.mergeLtp },
    { value: "Backup", label: t.mergeBackup },
  ];

  const pushLog = useCallback((level: LogEntry["level"], message: string) => {
    setLogs((prev) => [
      { id: Date.now() + Math.random(), time: nowTime(), level, message },
      ...prev.slice(0, 149),
    ]);
  }, []);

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
    if (import.meta.env.DEV && demoScenario) {
      import("./demoState").then(({ buildDemoState }) => {
        const s = buildDemoState(demoScenario);
        setLocale(s.locale);
        setInterfaces(s.interfaces);
        setSelectedIface(s.selectedIface);
        setDevices(s.devices);
        setDeviceStatus(s.deviceStatus);
        setSelectedMac(s.selectedMac);
        setActiveTab(s.activeTab);
        setBasicInfo(s.basicInfo);
        setOrigBasic(s.origBasic);
        setDraftBasic(s.draftBasic);
        setOrigNodeA(s.origNodeA);
        setDraftNodeA(s.draftNodeA);
        setOrigNodeB(null);
        setDraftNodeB(null);
        setLogs(s.logs);
        setLogsOpen(s.logsOpen);
        setIpSafetyModal(s.ipSafetyModal);
      });
      return;
    }
    refreshInterfaces();
  }, [refreshInterfaces, demoScenario]);

  const selectedDevice = useMemo(
    () => devices.find((d) => formatMac(d.identity.mac) === selectedMac) ?? null,
    [devices, selectedMac]
  );

  const loadDeviceConfig = useCallback(
    async (dev: DiscoveredDevice) => {
      setLoadingConfig(true);
      setBanner(null);
      setShowResetModal(false);
      setIpSafetyModal(null);
      setActiveTab("basic");
      const macStr = formatMac(dev.identity.mac);
      try {
        const ifaceToUse = selectedIface || dev.interface_name || null;
        const bundle = await readDeviceConfig(dev, ifaceToUse);
        setBasicInfo(bundle.basic_info);
        setOrigBasic(cloneJson(bundle.basic_settings));
        setDraftBasic(cloneJson(bundle.basic_settings));
        setOrigNodeA(cloneJson(bundle.node_a_settings));
        setDraftNodeA(cloneJson(bundle.node_a_settings));
        setOrigNodeB(bundle.node_b_settings ? cloneJson(bundle.node_b_settings) : null);
        setDraftNodeB(bundle.node_b_settings ? cloneJson(bundle.node_b_settings) : null);
        setDeviceStatus((prev) => ({ ...prev, [macStr]: "loaded" }));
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
        setOrigNodeB(null);
        setDraftNodeB(null);
        setDeviceStatus((prev) => ({ ...prev, [macStr]: "error" }));
        const msg = `Failed to read config from ${macStr}: ${String(err)}`;
        setBanner({ level: "error", text: msg });
        pushLog("error", msg);
      } finally {
        setLoadingConfig(false);
      }
    },
    [pushLog, selectedIface]
  );

  const handleSearch = async () => {
    setSearching(true);
    setBanner(null);
    try {
      const iface = selectedIface || null;
      const { devices: found, logs: diagLogs } = await discoverDevices(iface, 2000);
      appendDiagLogs(diagLogs);
      setDevices(found);
      const nextStatus: Record<string, DeviceStatus> = {};
      for (const d of found) {
        nextStatus[formatMac(d.identity.mac)] = "ok";
      }
      setDeviceStatus(nextStatus);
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
        setOrigNodeB(null);
        setDraftNodeB(null);
      }
    } catch (err) {
      const msg = `Search failed: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    } finally {
      setSearching(false);
    }
  };

  const handleStopSearch = async () => {
    try {
      await cancelDiscovery();
      pushLog("info", "Requested search stop...");
    } catch (err) {
      pushLog("error", `Failed to cancel search: ${String(err)}`);
    }
  };

  const handleIpSearch = async () => {
    const trimmed = ipQuery.trim();
    if (!isValidIpv4(trimmed)) {
      setBanner({ level: "error", text: `${t.errInvalidIp} (${trimmed})` });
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
      setDeviceStatus((prev) => ({ ...prev, [mac]: "ok" }));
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
    setDeviceStatus({});
    setSelectedMac(null);
    setBasicInfo(null);
    setOrigBasic(null);
    setDraftBasic(null);
    setOrigNodeA(null);
    setDraftNodeA(null);
    setOrigNodeB(null);
    setDraftNodeB(null);
    setBanner(null);
    setShowResetModal(false);
    setIpSafetyModal(null);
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

  const nodeBDirty = useMemo(
    () => JSON.stringify(origNodeB) !== JSON.stringify(draftNodeB),
    [origNodeB, draftNodeB]
  );

  const isDirty = basicDirty || nodeADirty || nodeBDirty;

  const localValidationError = useMemo(() => {
    if (!draftBasic || !draftNodeA || !selectedDevice) return null;
    if (draftBasic.device_name.trim().length === 0) return t.errDeviceNameEmpty;
    if (draftBasic.device_name.length > 31) return t.errDeviceNameLen;
    if (!/^[\x20-\x7E]*$/.test(draftBasic.device_name)) return t.errDeviceNameAscii;
    if (draftBasic.ip_mode === "Custom") {
      if (!isValidIpv4(draftBasic.custom_ip)) return `${t.customIpLabel}: ${t.errInvalidIp}`;
      if (!isValidIpv4(draftBasic.custom_subnet_mask)) {
        return `${t.subnetMaskLabel}: ${t.errInvalidIp}`;
      }
      if (!isValidIpv4(draftBasic.custom_gateway)) return `${t.gatewayLabel}: ${t.errInvalidIp}`;
    }
    const count = nodeAPortCount(selectedDevice.identity.device_type);
    for (let i = 0; i < count; i++) {
      const p = draftNodeA.ports[i];
      if (!Number.isInteger(p.universe) || p.universe < 0 || p.universe > 255) {
        return `DMX ${i + 1}: ${t.errUniverseRange}`;
      }
      if (!Number.isInteger(p.frame_rate) || p.frame_rate < 10 || p.frame_rate > 40) {
        return `DMX ${i + 1}: ${t.errFrameRateRange}`;
      }
      if (p.unicast_enabled && !isValidIpv4(p.unicast_ip)) {
        return `DMX ${i + 1}: ${t.errInvalidIp}`;
      }
    }
    if (draftNodeB) {
      for (let i = 0; i < draftNodeB.ports.length; i++) {
        const p = draftNodeB.ports[i];
        if (!Number.isInteger(p.universe) || p.universe < 0 || p.universe > 255) {
          return `DMX ${i + 5}: ${t.errUniverseRange}`;
        }
        if (!Number.isInteger(p.frame_rate) || p.frame_rate < 10 || p.frame_rate > 40) {
          return `DMX ${i + 5}: ${t.errFrameRateRange}`;
        }
        if (p.unicast_enabled && !isValidIpv4(p.unicast_ip)) {
          return `DMX ${i + 5}: ${t.errInvalidIp}`;
        }
      }
    }
    return null;
  }, [draftBasic, draftNodeA, draftNodeB, selectedDevice, t]);

  const buildBackupSnapshot = useCallback((): ExportedConfig | null => {
    if (!selectedDevice || !origBasic || !origNodeA) return null;
    return {
      format_version: 1,
      device_type: formatDeviceType(selectedDevice.identity.device_type),
      basic_settings: origBasic,
      node_a_settings: origNodeA,
      node_b_settings: origNodeB,
    };
  }, [selectedDevice, origBasic, origNodeA, origNodeB]);

  const executeApply = async () => {
    if (!selectedDevice || !origBasic || !draftBasic || !draftNodeA) return;
    setApplying(true);
    setIpSafetyModal(null);
    setBanner(null);
    const mac = formatMac(selectedDevice.identity.mac);
    const iface = selectedIface || selectedDevice.interface_name || null;

    try {
      const res = await applyDeviceConfig({
        identity: selectedDevice.identity,
        targetIp: selectedDevice.ip,
        ifaceName: iface,
        originalBasicSettings: origBasic,
        basicSettings: basicDirty ? draftBasic : null,
        nodeASettings: nodeADirty ? draftNodeA : null,
        nodeBSettings: nodeBDirty ? draftNodeB : null,
        backupSnapshot: buildBackupSnapshot(),
      });

      if (res.backup_path) {
        pushLog("info", `Saved automatic backup: ${res.backup_path}`);
      }
      setOrigBasic(cloneJson(draftBasic));
      setOrigNodeA(cloneJson(draftNodeA));
      if (draftNodeB) setOrigNodeB(cloneJson(draftNodeB));
      setBanner({ level: "info", text: t.verifyingNodeMsg });
      pushLog("info", `Committed settings to ${mac}; verifying post-reboot reachability...`);

      // Wait briefly for device reboot, then probe via broadcast search
      await new Promise((r) => setTimeout(r, 2200));
      const { devices: refreshed } = await discoverDevices(iface, 1500);
      const matched = refreshed.find((d) => formatMac(d.identity.mac) === mac);
      if (matched) {
        setDevices((prev) =>
          prev.map((d) => (formatMac(d.identity.mac) === mac ? matched : d))
        );
        setBanner({ level: "success", text: `${t.verifySuccessMsg} (${matched.ip})` });
        pushLog("success", `${t.verifySuccessMsg} (${mac} @ ${matched.ip})`);
        await loadDeviceConfig(matched);
      } else {
        setBanner({ level: "info", text: t.verifyUnreachableMsg });
        pushLog("info", t.verifyUnreachableMsg);
      }
    } catch (err) {
      const msg = `Failed to apply settings: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    } finally {
      setApplying(false);
    }
  };

  const handleApplyClicked = async () => {
    if (!selectedDevice || !origBasic || !draftBasic || !draftNodeA || localValidationError) {
      return;
    }
    try {
      const assessment = await validateSettingsChange(
        selectedDevice.identity.device_type,
        origBasic,
        draftBasic
      );
      if (!assessment.valid) {
        const errText = assessment.issues
          .filter((i) => i.severity === "Error")
          .map((i) => i.detail)
          .join(" ");
        setBanner({ level: "error", text: errText || t.errInvalidIp });
        pushLog("error", `Validation blocked write: ${errText}`);
        return;
      }
      if (assessment.ip_changed || assessment.issues.length > 0) {
        setIpSafetyModal(assessment);
        return;
      }
      await executeApply();
    } catch (err) {
      const msg = `Safety check failed: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    }
  };

  const handleFactoryReset = async () => {
    if (!selectedDevice) return;
    setApplying(true);
    setShowResetModal(false);
    setBanner(null);
    const mac = formatMac(selectedDevice.identity.mac);
    try {
      const iface = selectedIface || selectedDevice.interface_name || null;
      const res = await factoryResetDevice({
        identity: selectedDevice.identity,
        targetIp: selectedDevice.ip,
        ifaceName: iface,
        backupSnapshot: buildBackupSnapshot(),
      });
      if (res.backup_path) {
        pushLog("info", `Saved pre-reset backup: ${res.backup_path}`);
      }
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

  const handleRevert = () => {
    if (origBasic) setDraftBasic(cloneJson(origBasic));
    if (origNodeA) setDraftNodeA(cloneJson(origNodeA));
    if (origNodeB) setDraftNodeB(cloneJson(origNodeB));
    setBanner(null);
    pushLog("info", "Reverted unsaved changes in editor.");
  };

  const applyImportedConfig = (imported: ExportedConfig, sourceLabel: string) => {
    setDraftBasic((prev) =>
      prev
        ? {
            ...imported.basic_settings,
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
      prev ? { ...imported.node_a_settings, trailing: prev.trailing } : imported.node_a_settings
    );
    if (imported.node_b_settings) {
      setDraftNodeB((prev) =>
        prev
          ? { ...imported.node_b_settings!, trailing: prev.trailing }
          : imported.node_b_settings!
      );
    }
    const msg = `Loaded settings from ${sourceLabel} into editor. Click Apply to write.`;
    setBanner({ level: "info", text: msg });
    pushLog("info", msg);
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
        node_b_settings: draftNodeB,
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
      applyImportedConfig(imported, filePath);
    } catch (err) {
      const msg = `Import failed: ${String(err)}`;
      setBanner({ level: "error", text: msg });
      pushLog("error", msg);
    }
  };

  const handleOpenBackupsModal = async () => {
    try {
      const items = await listBackups();
      setBackupsList(items);
      setShowBackupsModal(true);
    } catch (err) {
      pushLog("error", `Failed to list backups: ${String(err)}`);
    }
  };

  const handleLoadBackupItem = async (item: BackupSummary) => {
    if (!selectedDevice || !draftBasic || !draftNodeA) return;
    try {
      const imported = await importConfigFile(item.path);
      applyImportedConfig(imported, item.filename);
      setShowBackupsModal(false);
    } catch (err) {
      pushLog("error", `Failed to load backup: ${String(err)}`);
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

  const updatePortA = (idx: number, patch: Partial<DmxPortConfig>) => {
    setDraftNodeA((prev) => {
      if (!prev) return prev;
      return { ...prev, ports: prev.ports.map((p, i) => (i === idx ? { ...p, ...patch } : p)) };
    });
  };

  const updatePortB = (idx: number, patch: Partial<DmxPortConfig>) => {
    setDraftNodeB((prev) => {
      if (!prev) return prev;
      return { ...prev, ports: prev.ports.map((p, i) => (i === idx ? { ...p, ...patch } : p)) };
    });
  };

  const applyCustomPreset = (ip: string, mask: string, gw: string) => {
    setDraftBasic((prev) =>
      prev
        ? {
            ...prev,
            ip_mode: "Custom",
            custom_ip: ip,
            custom_subnet_mask: mask,
            custom_gateway: gw,
          }
        : prev
    );
  };

  const renderPortGrid = (
    ports: DmxPortConfig[],
    portOffset: number,
    onUpdate: (idx: number, patch: Partial<DmxPortConfig>) => void
  ) => (
    <div className="ports-grid">
      {ports.map((port, idx) => (
        <div className="port-card" key={idx}>
          <div className="port-card-header">
            <span className="port-title">DMX {portOffset + idx + 1}</span>
            <span className="mono port-universe-tag">
              UNIVERSE = {port.universe} ({formatUniverseSubNet(port.universe)})
            </span>
          </div>

          <div className="port-fields">
            <label className="field-inline">
              <span>{t.modeLabel}</span>
              <select
                className="input"
                value={port.mode}
                onChange={(e) => onUpdate(idx, { mode: e.target.value as PortMode })}
              >
                {portModeOptions.map((o) => (
                  <option key={o.value} value={o.value}>
                    {o.label}
                  </option>
                ))}
              </select>
            </label>

            <label className="field-inline">
              <span>{t.universeLabel}</span>
              <input
                type="number"
                min={0}
                max={255}
                className="input mono"
                value={port.universe}
                onChange={(e) =>
                  onUpdate(idx, {
                    universe: Math.max(0, Math.min(255, Number(e.target.value) || 0)),
                  })
                }
              />
            </label>

            <label className="field-inline">
              <span>{t.mergeLabel}</span>
              <select
                className="input"
                value={port.merge}
                onChange={(e) => onUpdate(idx, { merge: e.target.value as MergeMode })}
              >
                {mergeOptions.map((o) => (
                  <option key={o.value} value={o.value}>
                    {o.label}
                  </option>
                ))}
              </select>
            </label>

            <label className="field-inline">
              <span>{t.frameRateLabel}</span>
              <input
                type="number"
                min={10}
                max={40}
                className="input mono"
                value={port.frame_rate}
                onChange={(e) =>
                  onUpdate(idx, {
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
                  onChange={(e) => onUpdate(idx, { unicast_enabled: e.target.checked })}
                />
                <span>{t.unicastIpLabel}</span>
              </label>
              <input
                type="text"
                className="input mono"
                disabled={!port.unicast_enabled}
                value={port.unicast_ip}
                onChange={(e) => onUpdate(idx, { unicast_ip: e.target.value })}
              />
            </div>
          </div>
        </div>
      ))}
    </div>
  );

  return (
    <div className="app-shell">
      {/* Top Toolbar */}
      <header className="toolbar">
        <div className="toolbar-group">
          <label className="iface-select-wrap">
            <span className="toolbar-label">{t.nicLabel}</span>
            <select
              value={selectedIface}
              onChange={(e) => setSelectedIface(e.target.value)}
              disabled={searching}
            >
              <option value="">{t.allInterfaces}</option>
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
            title={t.refreshNicsTitle}
          >
            ↻
          </button>
        </div>

        <div className="toolbar-group">
          {searching ? (
            <button className="btn btn-danger" onClick={handleStopSearch}>
              {t.stopSearch} ({searchElapsedSec}s)
            </button>
          ) : (
            <button className="btn btn-primary" onClick={handleSearch}>
              {t.search}
            </button>
          )}
          <button
            className="btn"
            onClick={() => setShowIpPrompt((v) => !v)}
            disabled={searching}
          >
            {t.ipSearch}
          </button>
          <button className="btn" onClick={handleClear} disabled={devices.length === 0}>
            {t.clear}
          </button>
        </div>

        <div className="toolbar-spacer" />

        <div className="toolbar-group">
          <button
            className="btn"
            onClick={handleImport}
            disabled={!selectedDevice || !draftBasic}
          >
            {t.importBtn}
          </button>
          <button
            className="btn"
            onClick={handleExport}
            disabled={!selectedDevice || !draftBasic}
          >
            {t.exportBtn}
          </button>
          <button className="btn" onClick={handleOpenBackupsModal}>
            {t.backupsBtn}
          </button>
          <button className="btn" onClick={handleOpenWeb} disabled={!selectedDevice}>
            {t.webConfigBtn} ↗
          </button>
          <div className="lang-switch" role="group" aria-label="Language">
            <button
              className={`lang-btn ${locale === "en" ? "active" : ""}`}
              onClick={() => setLocale("en")}
            >
              EN
            </button>
            <button
              className={`lang-btn ${locale === "ja" ? "active" : ""}`}
              onClick={() => setLocale("ja")}
            >
              日本語
            </button>
          </div>
          <button className="btn" onClick={() => setShowAboutModal(true)}>
            {t.aboutBtn}
          </button>
        </div>
      </header>

      {showIpPrompt && (
        <div className="ip-search-bar">
          <span className="toolbar-label">{t.directIpProbe}</span>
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
            {t.probeBtn}
          </button>
          <button className="btn" onClick={() => setShowIpPrompt(false)}>
            {t.cancelBtn}
          </button>
        </div>
      )}

      {/* Main Split View */}
      <main className="main-split">
        <aside className="sidebar">
          <div className="pane-header">
            <span>{t.devicesTitle}</span>
            <span className="badge">{devices.length}</span>
          </div>

          {devices.length === 0 ? (
            <div className="empty-state">
              <p className="empty-title">{t.noDevicesTitle}</p>
              <p className="empty-sub">{t.noDevicesSub}</p>
            </div>
          ) : (
            <ul className="device-list">
              {devices.map((dev, index) => {
                const mac = formatMac(dev.identity.mac);
                const active = mac === selectedMac;
                const st = deviceStatus[mac] ?? "ok";
                const statusText =
                  st === "loaded"
                    ? t.statusLoaded
                    : st === "error"
                    ? t.statusError
                    : t.statusOk;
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
                          #{index + 1} {formatDeviceType(dev.identity.device_type)}
                        </span>
                        <span className={`status-pill status-${st}`}>{statusText}</span>
                      </div>
                      <div className="device-item-mid">
                        <span className="device-item-ip mono">{dev.ip}</span>
                        {dev.interface_name && (
                          <span className="iface-pill">{dev.interface_name}</span>
                        )}
                      </div>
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
              <p className="empty-title">{t.selectDeviceTitle}</p>
              <p className="empty-sub">{t.selectDeviceSub}</p>
            </div>
          ) : loadingConfig ? (
            <div className="empty-state large">
              <p className="empty-title">
                {t.readingConfig} {selectedDevice.ip}...
              </p>
            </div>
          ) : !basicInfo || !draftBasic || !draftNodeA ? (
            <div className="empty-state large">
              <p className="empty-title">{t.unableToLoad}</p>
              <button className="btn btn-primary" onClick={() => loadDeviceConfig(selectedDevice)}>
                {t.retryBtn}
              </button>
            </div>
          ) : (
            <div className="editor-content">
              <div className="info-card">
                <div className="info-card-title">
                  <div>
                    <h2>{formatDeviceType(selectedDevice.identity.device_type)}</h2>
                    <span className="mono sub-id">
                      MAC {formatMac(selectedDevice.identity.mac)} · IP {selectedDevice.ip}
                    </span>
                  </div>
                  {isDirty && <span className="dirty-pill">{t.unsavedChanges}</span>}
                </div>
                <div className="info-grid">
                  <div>
                    <span className="info-label">{t.moduleLabel}</span>
                    <span className="info-value">{basicInfo.module_name || "-"}</span>
                  </div>
                  <div>
                    <span className="info-label">{t.hardwareLabel}</span>
                    <span className="info-value">{basicInfo.hardware_version || "-"}</span>
                  </div>
                  <div>
                    <span className="info-label">{t.firmwareLabel}</span>
                    <span className="info-value">{basicInfo.firmware_version || "-"}</span>
                  </div>
                  <div>
                    <span className="info-label">{t.serialLabel}</span>
                    <span className="info-value mono">{basicInfo.serial_number}</span>
                  </div>
                  <div>
                    <span className="info-label">{t.nodeAMacLabel}</span>
                    <span className="info-value mono">{formatMac(basicInfo.node_a_mac, "-")}</span>
                  </div>
                  {hasNodeB(selectedDevice.identity.device_type) && (
                    <div>
                      <span className="info-label">{t.nodeBMacLabel}</span>
                      <span className="info-value mono">
                        {formatMac(basicInfo.node_b_mac, "-")}
                      </span>
                    </div>
                  )}
                </div>
              </div>

              <div className="tabs">
                <button
                  className={`tab ${activeTab === "basic" ? "active" : ""}`}
                  onClick={() => setActiveTab("basic")}
                >
                  {t.tabBasic}
                </button>
                <button
                  className={`tab ${activeTab === "nodeA" ? "active" : ""}`}
                  onClick={() => setActiveTab("nodeA")}
                >
                  {t.tabNodeA} (1–{nodeAPortCount(selectedDevice.identity.device_type)})
                </button>
                {hasNodeB(selectedDevice.identity.device_type) && draftNodeB && (
                  <button
                    className={`tab ${activeTab === "nodeB" ? "active" : ""}`}
                    onClick={() => setActiveTab("nodeB")}
                  >
                    {t.tabNodeB}
                  </button>
                )}
              </div>

              <div className="tab-body">
                {activeTab === "basic" ? (
                  <div className="form-grid">
                    <div className="field-card">
                      <h3>{t.generalSection}</h3>
                      <label className="field">
                        <span>{t.deviceNameLabel}</span>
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
                        <span>{t.dmxHoldLabel}</span>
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
                          {dmxHoldOptions.map((o) => (
                            <option key={o.value} value={o.value}>
                              {o.label}
                            </option>
                          ))}
                        </select>
                      </label>
                      <label className="field">
                        <span>{t.displayHoldLabel}</span>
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
                          {displayHoldOptions.map((o) => (
                            <option key={o.value} value={o.value}>
                              {o.label}
                            </option>
                          ))}
                        </select>
                      </label>
                      {hasRdm(selectedDevice.identity.device_type) && (
                        <label className="field">
                          <span>{t.rdmEnableLabel}</span>
                          <select
                            className="input"
                            value={draftBasic.reserved_22 ? "1" : "0"}
                            onChange={(e) =>
                              setDraftBasic({
                                ...draftBasic,
                                reserved_22: e.target.value === "1" ? 1 : 0,
                              })
                            }
                          >
                            <option value="0">{t.rdmOff}</option>
                            <option value="1">{t.rdmOn}</option>
                          </select>
                        </label>
                      )}
                    </div>

                    <div className="field-card">
                      <h3>{t.networkNodeASection}</h3>
                      <label className="field">
                        <span>{t.ipConfigLabel}</span>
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
                          {ipModeOptions.map((o) => (
                            <option key={o.value} value={o.value}>
                              {o.label}
                            </option>
                          ))}
                        </select>
                      </label>

                      <div className="active-net-box">
                        <span className="info-label">{t.currentActiveNet}</span>
                        <span className="mono">
                          {draftBasic.active_ip} / {draftBasic.active_subnet_mask} (GW{" "}
                          {draftBasic.active_gateway})
                        </span>
                      </div>

                      <div className="preset-row">
                        <span className="info-label">{t.quickPresets}</span>
                        <button
                          type="button"
                          className="btn-chip mono"
                          onClick={() => applyCustomPreset("2.100.10.1", "255.0.0.0", "0.0.0.0")}
                        >
                          2.100.10.1/8
                        </button>
                        <button
                          type="button"
                          className="btn-chip mono"
                          onClick={() => applyCustomPreset("10.100.10.1", "255.0.0.0", "0.0.0.0")}
                        >
                          10.100.10.1/8
                        </button>
                        <button
                          type="button"
                          className="btn-chip mono"
                          onClick={() =>
                            applyCustomPreset("192.168.1.50", "255.255.255.0", "192.168.1.1")
                          }
                        >
                          192.168.1.50/24
                        </button>
                      </div>

                      <label className="field">
                        <span>{t.customIpLabel}</span>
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
                        <span>{t.subnetMaskLabel}</span>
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
                        <span>{t.gatewayLabel}</span>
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

                    {hasNodeB(selectedDevice.identity.device_type) && (
                      <div className="field-card">
                        <h3>{t.networkNodeBSection}</h3>
                        <div className="active-net-box">
                          <span className="info-label">{t.currentActiveNet}</span>
                          <span className="mono">
                            {bytesToIpv4(draftBasic.node_b_active_net, 0)} /{" "}
                            {bytesToIpv4(draftBasic.node_b_active_net, 4)} (GW{" "}
                            {bytesToIpv4(draftBasic.node_b_active_net, 8)})
                          </span>
                        </div>
                        {[0, 4, 8].map((offset, idx) => {
                          const labels = [t.customIpLabel, t.subnetMaskLabel, t.gatewayLabel];
                          const currentVal = bytesToIpv4(draftBasic.node_b_custom_net, offset);
                          return (
                            <label className="field" key={offset}>
                              <span>{labels[idx]}</span>
                              <input
                                type="text"
                                className="input mono"
                                defaultValue={currentVal}
                                disabled={draftBasic.ip_mode !== "Custom"}
                                onBlur={(e) => {
                                  const bytes = parseIpv4Bytes(e.target.value);
                                  if (bytes) {
                                    const copy = [...draftBasic.node_b_custom_net];
                                    copy.splice(offset, 4, ...bytes);
                                    setDraftBasic({ ...draftBasic, node_b_custom_net: copy });
                                  }
                                }}
                              />
                            </label>
                          );
                        })}
                      </div>
                    )}
                  </div>
                ) : activeTab === "nodeA" ? (
                  renderPortGrid(
                    draftNodeA.ports.slice(0, nodeAPortCount(selectedDevice.identity.device_type)),
                    0,
                    updatePortA
                  )
                ) : (
                  draftNodeB && renderPortGrid(draftNodeB.ports, 4, updatePortB)
                )}
              </div>

              <footer className="editor-footer">
                <div className="footer-left">
                  <button
                    className="btn btn-danger-outline"
                    onClick={() => setShowResetModal(true)}
                    disabled={applying}
                  >
                    {t.factoryResetBtn}
                  </button>
                </div>

                <div className="footer-right">
                  {localValidationError && (
                    <span className="validation-err">{localValidationError}</span>
                  )}
                  <button className="btn" onClick={handleRevert} disabled={!isDirty || applying}>
                    {t.revertBtn}
                  </button>
                  <button
                    className="btn"
                    onClick={() => loadDeviceConfig(selectedDevice)}
                    disabled={applying || loadingConfig}
                  >
                    {t.reloadBtn}
                  </button>
                  <button
                    className="btn btn-primary"
                    onClick={handleApplyClicked}
                    disabled={!isDirty || Boolean(localValidationError) || applying}
                  >
                    {applying ? t.applyingBtn : t.applyBtn}
                  </button>
                </div>
              </footer>
            </div>
          )}
        </section>
      </main>

      <section className="log-panel">
        <button className="log-toggle" onClick={() => setLogsOpen((v) => !v)}>
          <span>
            {t.activityLogTitle} ({logs.length})
          </span>
          <span>{logsOpen ? "▾" : "▸"}</span>
        </button>
        {logsOpen && (
          <div className="log-list mono">
            {logs.length === 0 ? (
              <div className="log-empty">{t.readyLog}</div>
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

      {/* IP Change Safety Confirmation Modal */}
      {ipSafetyModal && origBasic && draftBasic && (
        <div className="modal-backdrop">
          <div className="modal-card">
            <h3>{t.ipConfirmTitle}</h3>
            <p className="modal-sub">{t.ipConfirmSub}</p>

            {ipSafetyModal.ip_changed && (
              <div className="diff-box mono">
                <div>
                  <strong>{t.beforeLabel}:</strong> {origBasic.ip_mode} · {origBasic.active_ip} /{" "}
                  {origBasic.active_subnet_mask}
                </div>
                <div>
                  <strong>{t.afterLabel}:</strong> {draftBasic.ip_mode} ·{" "}
                  {draftBasic.ip_mode === "Custom"
                    ? `${draftBasic.custom_ip} / ${draftBasic.custom_subnet_mask}`
                    : draftBasic.ip_mode}
                </div>
              </div>
            )}

            {ipSafetyModal.issues.length > 0 && (
              <ul className="issue-list">
                {ipSafetyModal.issues.map((issue, idx) => (
                  <li key={idx} className={`issue-item issue-${issue.severity.toLowerCase()}`}>
                    <strong>[{issue.severity}]</strong> {issue.detail}
                  </li>
                ))}
              </ul>
            )}

            {ipSafetyModal.suggested_host_ip && (
              <div className="hint-box">
                <span>{t.macSuggestedHint} </span>
                <strong className="mono">{ipSafetyModal.suggested_host_ip}</strong>
              </div>
            )}

            <div className="modal-actions">
              <button className="btn" onClick={() => setIpSafetyModal(null)}>
                {t.cancelBtn}
              </button>
              <button className="btn btn-primary" onClick={executeApply} disabled={applying}>
                {t.confirmWriteBtn}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Factory Reset Modal */}
      {showResetModal && (
        <div className="modal-backdrop">
          <div className="modal-card">
            <h3>{t.resetConfirmTitle}</h3>
            <p className="modal-sub">{t.resetConfirmDesc}</p>
            <div className="modal-actions">
              <button className="btn" onClick={() => setShowResetModal(false)}>
                {t.cancelBtn}
              </button>
              <button
                className="btn btn-danger"
                onClick={handleFactoryReset}
                disabled={applying}
              >
                {t.confirmResetBtn}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Backups Modal */}
      {showBackupsModal && (
        <div className="modal-backdrop">
          <div className="modal-card wide">
            <h3>{t.backupsModalTitle}</h3>
            {backupsList.length === 0 ? (
              <p className="modal-sub">{t.noBackupsMsg}</p>
            ) : (
              <div className="backup-table-wrap">
                <table className="backup-table">
                  <thead>
                    <tr>
                      <th>Time</th>
                      <th>Device</th>
                      <th>Name</th>
                      <th>Active IP</th>
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {backupsList.map((b) => (
                      <tr key={b.path}>
                        <td className="mono">{formatUnixTime(b.created_unix_secs)}</td>
                        <td>{b.device_type}</td>
                        <td>{b.device_name}</td>
                        <td className="mono">{b.active_ip}</td>
                        <td>
                          <button
                            className="btn"
                            disabled={!selectedDevice || !draftBasic}
                            onClick={() => handleLoadBackupItem(b)}
                          >
                            {t.loadIntoEditorBtn}
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            <div className="modal-actions">
              <button className="btn" onClick={() => openBackupsDir()}>
                {t.openFolderBtn}
              </button>
              <button className="btn btn-primary" onClick={() => setShowBackupsModal(false)}>
                {t.closeBtn}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* About Modal */}
      {showAboutModal && (
        <div className="modal-backdrop">
          <div className="modal-card">
            <h3>{t.aboutTitle}</h3>
            <p className="modal-sub">v0.1.0</p>
            <p>{t.aboutDesc}</p>
            <p className="mono">{t.aboutLicense}</p>
            <div className="hint-box">{t.aboutTip}</div>
            <div className="modal-actions">
              <button className="btn btn-primary" onClick={() => setShowAboutModal(false)}>
                {t.closeBtn}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
