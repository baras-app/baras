// Runs before the page does. What goes wrong in the page is sent to baras.log: errors nobody caught, a script or style
// that did not load, and what the frontend logs itself (app/src/logging.rs).
(() => {
    const REPEAT_MS = 60000;
    const MAX_TEXTS = 100;
    const MAX_LENGTH = 4000;
    const recent = new Map();

    function send(level, message, repeats) {
        // Logging must never be the next error
        try {
            window.__TAURI_INTERNALS__.invoke('log_from_page', { level, message, repeats }).catch(() => {});
        } catch {}
    }

    // The same text again within a minute is only counted
    window.barasLog = (level, text) => {
        const message = text.slice(0, MAX_LENGTH);
        const known = recent.get(message);
        if (known) {
            known.repeats += 1;
            return;
        }
        if (recent.size >= MAX_TEXTS) return;
        const entry = { repeats: 0 };
        recent.set(message, entry);
        send(level, message, 0);
        setTimeout(() => {
            recent.delete(message);
            if (entry.repeats > 0) send(level, message, entry.repeats);
        }, REPEAT_MS);
    };

    // WebKit leaves the message out of the stack, Chromium repeats it there
    function described(error) {
        const text = String(error);
        const stack = error?.stack ?? '';
        return stack.startsWith(text) ? stack : `${text} ${stack}`.trim();
    }

    window.addEventListener(
        'error',
        (event) => {
            if (event.target !== window) {
                const from = event.target.src || event.target.href;
                // A data URL is a picture, not an address
                if (from && !from.startsWith('data:')) window.barasLog('error', `Failed to load ${from}`);
                return;
            }
            // Harmless: the observer goes on in the next frame
            if (event.message.startsWith('ResizeObserver loop')) return;
            const at = `${event.filename}:${event.lineno}:${event.colno}`;
            window.barasLog('error', `${event.error ? described(event.error) : event.message} at ${at}`);
        },
        true,
    );
    window.addEventListener('unhandledrejection', (event) => {
        window.barasLog('error', `Unhandled rejection: ${described(event.reason)}`);
    });
})();
