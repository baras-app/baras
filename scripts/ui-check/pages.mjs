// The pages ui-check visits. A step is { click: selector }, { key: name },
// { resize: "WxH" } or { wait: ms }; a click whose selector matches nothing
// is reported as missing-target. Pages marked `data` need the recorded fixture.
const tab = (icon) => `.header-tabs .tab-btn:has(> i.${icon})`;

const statistics = (icon) => [{ click: ".header-tabs .nav-menu-caret" }, { click: `.nav-menu-item:has(> i.${icon})` }];
const encounter = [{ click: tab("fa-magnifying-glass-chart") }, { click: ".sidebar-encounter-item" }, { wait: 600 }];
// The Analysis view tabs, in the order of data_explorer/view_tabs.rs
const VIEW_COUNT = 12;

const DATA = [
  ...Array.from({ length: VIEW_COUNT }, (_, n) => ({
    id: `view-${n + 1}`, data: true,
    steps: [...encounter, { click: `.explorer-views .data-tab:nth-of-type(${n + 1})` }, { wait: 600 }],
  })),
  { id: "boss-stats", data: true, steps: statistics("fa-chart-column") },
  { id: "raid-summaries", data: true, steps: statistics("fa-dungeon") },
  { id: "pvp-stats", data: true, steps: statistics("fa-crosshairs") },
  { id: "dummy-parses", data: true, steps: statistics("fa-bullseye") },
  { id: "multi-select", data: true, steps: [...statistics("fa-chart-column"), { click: ".multi-select .select-trigger" }] },
  { id: "timer-drawer", data: true, steps: [{ click: tab("fa-stopwatch") }, { click: ".sidebar-encounter-item" }, { click: ".timer-cols" }] },
  { id: "character-editor", data: true, steps: [{ click: tab("fa-users") }, { click: '.char-actions button[title="Edit"]' }] },
  { id: "alacrity-popover", data: true, steps: [{ click: ".alac-menu .btn-session-settings" }] },
];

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
  ...DATA,
];
