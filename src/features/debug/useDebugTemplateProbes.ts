import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "../../tauri";
import type { CvConfig } from "../../types/cv";
import { debugTiming } from "./debugTiming";
import { timestamp, type DebugPagePrefs } from "./debugPageHelpers";
import type { DebugHistoryEntry, DebugLog, DebugTemplateFileDto, ElementMatchDto, ProbeResult } from "./debugTypes";

export function useDebugTemplateProbes(
  initialPrefs: DebugPagePrefs,
  log: DebugLog,
  pushHistory: (entry: Omit<DebugHistoryEntry, "id" | "timestamp">) => void,
) {
  const timingEnabled = debugTiming.enabled;
  const [cvConfig, setCvConfig] = useState<CvConfig | null>(null);
  const [templateFiles, setTemplateFiles] = useState<DebugTemplateFileDto[]>([]);
  const templateKeys = useMemo(
    () => templateFiles.map((file) => file.templateKey),
    [templateFiles]
  );
  const [selectedScreen, setSelectedScreen] = useState<string>(
    initialPrefs.selectedScreen ?? ""
  );
  const [selectedElement, setSelectedElement] = useState<string>(
    initialPrefs.selectedElement ?? ""
  );
  const [rawTemplateInput, setRawTemplateInput] = useState(
    initialPrefs.rawTemplateInput ?? ""
  );
  const [threshold, setThreshold] = useState(
    typeof initialPrefs.threshold === "number" &&
      Number.isFinite(initialPrefs.threshold)
      ? Math.max(0, Math.min(1, initialPrefs.threshold))
      : 0.8
  );

  const [probes, setProbes] = useState<ProbeResult[]>([]);
  const [probing, setProbing] = useState(false);

  const loadConfig = useCallback(async () => {
    try {
      const cfg = await invoke<CvConfig>("debug_get_cv_config");
      setCvConfig(cfg);
      const screenNames = Object.keys(cfg.screens || {});
      log(`已加载 cv.json，screens: ${screenNames.join(", ") || "(空)"}`);
      setSelectedScreen((current) =>
        screenNames.length > 0 && !screenNames.includes(current)
          ? screenNames[0]
          : current
      );
    } catch (err) {
      log(`读取 cv.json 失败: ${err}`, "error");
    }
  }, [log]);

  const loadTemplateList = useCallback(async () => {
    try {
      const files = await invoke<DebugTemplateFileDto[]>(
        "debug_list_template_files"
      );
      if (!Array.isArray(files)) {
        throw new Error("debug_list_template_files 未返回数组");
      }
      setTemplateFiles(files);
      const keys = files.map((file) => file.templateKey);
      log(
        `已加载 ${keys.length} 个模板${keys.length > 0 ? ": " + keys.slice(0, 8).join(", ") + (keys.length > 8 ? " …" : "") : ""}`
      );
    } catch (err) {
      log(`读取模板列表失败: ${err}`, "error");
    }
  }, [log]);

  const collectElementNames = useCallback((screenName: string) => {
    if (!cvConfig) return [];
    const screen = cvConfig.screens[screenName];
    if (!screen) return [];

    const names: string[] = [];
    if (screen.detect) {
      names.push("detect");
    }
    if (screen.elements) {
      names.push(...Object.keys(screen.elements));
    }
    for (const [variantName, variant] of Object.entries(screen.variants || {})) {
      const prefix = `variants.${variantName}`;
      if (variant.detect) {
        names.push(`${prefix}.detect`);
      }
      if (variant.elements) {
        names.push(
          ...Object.keys(variant.elements).map((element) => `${prefix}.elements.${element}`)
        );
      }
    }
    return names;
  }, [cvConfig]);

  const resolveElementSpec = useCallback((screenName: string, elementName: string) => {
    if (!cvConfig) return null;
    const screen = cvConfig.screens[screenName];
    if (!screen) return null;
    if (elementName === "detect") return screen.detect ?? null;
    if (screen.elements?.[elementName]) return screen.elements[elementName];

    const match = /^variants\.([^.]+)\.(.+)$/.exec(elementName);
    if (!match) return null;
    const [, variantName, variantElement] = match;
    const variant = screen.variants?.[variantName];
    if (!variant) return null;
    if (variantElement === "detect") return variant.detect ?? null;
    if (variantElement.startsWith("elements.")) {
      return variant.elements?.[variantElement.slice("elements.".length)] ?? null;
    }
    return variant.elements?.[variantElement] ?? null;
  }, [cvConfig]);

  // Auto-select the first element when screen changes
  const elementNames = useMemo(() => {
    if (!selectedScreen) return [];
    return collectElementNames(selectedScreen);
  }, [collectElementNames, selectedScreen]);

  useEffect(() => {
    if (elementNames.length > 0 && !elementNames.includes(selectedElement)) {
      setSelectedElement(elementNames[0]);
    } else if (elementNames.length === 0) {
      setSelectedElement("");
    }
  }, [elementNames, selectedElement]);

  const screenNames = useMemo(
    () => (cvConfig ? Object.keys(cvConfig.screens) : []),
    [cvConfig]
  );

  const selectedElementSpec = useMemo(() => {
    if (!cvConfig || !selectedScreen || !selectedElement) return null;
    return resolveElementSpec(selectedScreen, selectedElement);
  }, [cvConfig, resolveElementSpec, selectedScreen, selectedElement]);

  const handleProbeByName = useCallback(async () => {
    if (!selectedScreen || !selectedElement) return;
    setProbing(true);
    log(
      `调用 debug_find_element_by_name (screen=${selectedScreen}, element=${selectedElement})`
    );
    try {
      const { value: match, ms: probeMs } = await debugTiming.runMeasured(
        "查找元素（按名称）",
        () =>
          invoke<ElementMatchDto>("debug_find_element_by_name", {
            screen: selectedScreen,
            element: selectedElement,
          })
      );
      const label = `${selectedScreen}.${selectedElement}`;
      const effectiveThreshold = selectedElementSpec?.threshold ?? 0.8;
      pushHistory({
        label,
        summary: `${match.found ? "命中" : "未命中"} · score ${match.score.toFixed(3)} · 阈值 ${effectiveThreshold.toFixed(2)}`,
        ok: match.found,
        elapsedMs: timingEnabled ? probeMs : undefined,
      });
      setProbes((prev) => [
        {
          label,
          threshold: effectiveThreshold,
          match,
          timestamp: timestamp(),
          elapsedMs: timingEnabled ? probeMs : undefined,
        },
        ...prev,
      ]);
      if (match.found) {
        log(
          `命中: ${label} | score=${match.score.toFixed(3)} | 中心=(${match.x.toFixed(3)}, ${match.y.toFixed(3)})`
        );
      } else {
        log(
          `未命中: ${label} | score=${match.score.toFixed(3)} (阈值=${effectiveThreshold})`,
          "warn"
        );
      }
    } catch (err) {
      log(`debug_find_element_by_name 失败: ${err}`, "error");
    } finally {
      setProbing(false);
    }
  }, [
    selectedScreen,
    selectedElement,
    selectedElementSpec,
    log,
    pushHistory,
    timingEnabled,
  ]);

  const handleProbeRaw = useCallback(async () => {
    const key = rawTemplateInput.trim();
    if (!key) return;
    setProbing(true);
    log(`调用 debug_find_element (templateKey=${key}, threshold=${threshold})`);
    try {
      const { value: match, ms: probeMs } = await debugTiming.runMeasured(
        "原始模板查找",
        () =>
          invoke<ElementMatchDto>("debug_find_element", {
            templateKey: key,
            threshold,
          })
      );
      setProbes((prev) => [
        {
          label: key,
          threshold,
          match,
          timestamp: timestamp(),
          elapsedMs: timingEnabled ? probeMs : undefined,
        },
        ...prev,
      ]);
      pushHistory({
        label: key,
        summary: `${match.found ? "命中" : "未命中"} · score ${match.score.toFixed(3)} · 阈值 ${threshold.toFixed(2)}`,
        ok: match.found,
        elapsedMs: timingEnabled ? probeMs : undefined,
      });
      if (match.found) {
        log(
          `命中: ${key} | score=${match.score.toFixed(3)} | 中心=(${match.x.toFixed(3)}, ${match.y.toFixed(3)})`
        );
      } else {
        log(
          `未命中: ${key} | score=${match.score.toFixed(3)} (阈值=${threshold})`,
          "warn"
        );
      }
    } catch (err) {
      log(`debug_find_element 失败: ${err}`, "error");
    } finally {
      setProbing(false);
    }
  }, [rawTemplateInput, threshold, log, pushHistory, timingEnabled]);

  return {
    loadConfig, loadTemplateList,
    selectedScreen, setSelectedScreen, screenNames,
    selectedElement, setSelectedElement, elementNames, selectedElementSpec,
    templateFiles, templateKeys, rawTemplateInput, setRawTemplateInput, threshold, setThreshold,
    probes, setProbes, probing, handleProbeByName, handleProbeRaw,
  };
}
