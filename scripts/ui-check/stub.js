// Stands in for the Tauri backend so the frontend runs in a plain browser.
// Answers come from window.__uiFixtures = { invoke: {cmd: [{args, value}]}, events: {name: payload} };
// a command with no recorded answer resolves null and is noted in window.__uiMissing.
(() => {
  const fixtures = window.__uiFixtures ?? {};
  const answers = fixtures.invoke ?? {};
  const events = fixtures.events ?? {};
  window.__uiMissing = {};
  const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

  window.__TAURI__ = {
    core: {
      invoke: (cmd, args) => {
        const recorded = answers[cmd];
        if (!recorded?.length) {
          window.__uiMissing[cmd] = true;
          return Promise.resolve(null);
        }
        const exact = recorded.find((r) => same(r.args, args));
        return Promise.resolve(structuredClone((exact ?? recorded[recorded.length - 1]).value));
      },
      convertFileSrc: (path) => path,
    },
    event: {
      listen: (name, callback) => {
        if (name in events) setTimeout(() => callback({ event: name, payload: structuredClone(events[name]) }), 0);
        return Promise.resolve(() => {});
      },
      emit: () => Promise.resolve(),
    },
    app: { getVersion: () => Promise.resolve("0.0.0-ui-check") },
    dialog: { open: () => Promise.resolve(null), save: () => Promise.resolve(null) },
  };
})();
