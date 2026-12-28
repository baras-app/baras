// The pages ui-check visits. A step is { click: selector, text?: "contains" }, { key: name },
// { resize: "WxH" } or { wait: ms }; a click whose selector matches nothing
// is reported as missing-target. Pages marked `data` need the recorded fixture.
// `cleanup` steps run after the page is checked, for anything Escape does not close.
const FILES_BUTTON = ".header-meta .header-files-btn:has(> i.fa-folder-open)";
const tab = (icon) => `.header-tabs .tab-btn:has(> i.${icon})`;

const statistics = (icon) => [{ click: tab("fa-chart-column") }, { click: `.stats-views .seg:has(> i.${icon})` }];
const encounter = [{ click: tab("fa-magnifying-glass-chart") }, { click: ".sidebar-encounter-item" }, { wait: 600 }];
const MORE_FILTERS_OFF = [{ click: ".history-more.active" }];
// An operation whose bundled definitions carry plenty of timers (the first area listed may have none)
const TIMERS_AREA = "Dxun";
// The Analysis view tabs, in the order of data_explorer/view_tabs.rs
const VIEW_COUNT = 12;

const DATA = [
  ...Array.from({ length: VIEW_COUNT }, (_, n) => ({
    id: `view-${n + 1}`, data: true,
    steps: [...encounter, { click: `.explorer-views .data-tab:nth-of-type(${n + 1})` }, { wait: 600 }],
  })),
  { id: "boss-stats", data: true, steps: statistics("fa-chart-column") },
  { id: "raid-summaries", data: true, steps: statistics("fa-dungeon") },
  // One run's recap (from Recent runs); the Clears Summary button leads back
  {
    id: "run-recap", data: true,
    steps: [...statistics("fa-dungeon"), { click: ".pull-history-table:not(.clears-table) .run-row" }, { wait: 600 }],
    cleanup: [{ click: ".stats-head > .btn" }],
  },
  { id: "pvp-stats", data: true, steps: statistics("fa-crosshairs") },
  { id: "dummy-parses", data: true, steps: statistics("fa-bullseye") },
  // The rail's extra filters stay open across pages unless toggled back
  { id: "more-filters", data: true, steps: [...statistics("fa-chart-column"), { click: ".history-more:not(.active)" }], cleanup: MORE_FILTERS_OFF },
  { id: "multi-select", data: true, steps: [...statistics("fa-chart-column"), { click: ".history-more:not(.active)" }, { click: ".multi-select .select-trigger" }], cleanup: MORE_FILTERS_OFF },
  { id: "timer-drawer", data: true, steps: [{ click: tab("fa-stopwatch") }, { click: ".sidebar-encounter-item", text: TIMERS_AREA }, { click: ".sidebar-boss-item:not(.disabled):not(.add)" }, { click: ".timer-cols" }] },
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
  // The drawer ignores Escape: only its own button closes it again
  { id: "files-drawer", steps: [{ click: FILES_BUTTON }], cleanup: [{ click: `${FILES_BUTTON}.active` }] },
  { id: "more-menu", steps: [{ click: ".header-meta .header-files-btn:has(> i.fa-ellipsis-vertical)" }] },
  ...DATA,
];
