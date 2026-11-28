// The pages ui-check visits. A step is { click: selector }, { key: name },
// { resize: "WxH" } or { wait: ms }; a click whose selector matches nothing
// is reported as missing-target.
const tab = (icon) => `.header-tabs .tab-btn:has(> i.${icon})`;

export const PAGES = [
  { id: "analysis", steps: [{ click: tab("fa-magnifying-glass-chart") }] },
  { id: "overlays", steps: [{ click: tab("fa-layer-group") }] },
  { id: "timers", steps: [{ click: tab("fa-stopwatch") }] },
  { id: "effects", steps: [{ click: tab("fa-heart-pulse") }] },
  { id: "statistics", steps: [{ click: tab("fa-chart-column") }] },
  { id: "logs", steps: [{ click: tab("fa-folder-tree") }] },
  { id: "characters", steps: [{ click: tab("fa-users") }] },
  { id: "settings", steps: [{ click: ".header-meta .header-files-btn:has(> i.fa-gear)" }] },
  { id: "files-drawer", steps: [{ click: ".header-meta .header-files-btn:has(> i.fa-folder-open)" }] },
  { id: "more-menu", steps: [{ click: tab("fa-ellipsis") }] },
];
