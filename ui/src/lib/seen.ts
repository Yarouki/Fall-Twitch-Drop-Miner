// Whether a person can see the window at all. A browser says `hidden` only for
// the tray. A minimised window, and one that lies under a game, still count as
// visible there, and everything on the page would go on moving for nobody. Rust
// looks at the desktop and says so (src-tauri/src/sight.rs).

import { getCurrentWindow } from '@tauri-apps/api/window';

/** The event Rust sends to this window, with true or false. */
const EVENT = 'seen';

let shown = true;
/** How many parts of the page need the news although nobody looks. */
let listening = 0;
const listeners = new Set<() => void>();

/** Whether anything drawn now would reach an eye. */
export function seen(): boolean {
    return shown && !document.hidden;
}

/** Whether the page goes on asking Rust for news: while it is seen, and behind
 *  another window for somebody who listens to the stream. */
export function polls(): boolean {
    return seen() || (listening > 0 && !document.hidden);
}

/** Keeps the news coming until the returned function is called. */
export function keepPolling(): () => void {
    let counted = true;
    listening += 1;

    return () => {
        if (counted) {
            counted = false;
            listening -= 1;
        }
    };
}

/** What Rust said last. app.css stops the running animations by the mark on the
 *  root element; they go on from the same place later. */
export function setShown(next: boolean): void {
    if (next === shown) {
        return;
    }

    shown = next;
    document.documentElement.toggleAttribute('data-unseen', !next);
    listeners.forEach((listener) => listener());
}

/** Calls `listener` whenever the window may have come into view or left it. */
export function onSight(listener: () => void): () => void {
    listeners.add(listener);
    document.addEventListener('visibilitychange', listener);

    return () => {
        listeners.delete(listener);
        document.removeEventListener('visibilitychange', listener);
    };
}

/** Listens to Rust for as long as the page lives. Without an answer the window
 *  counts as seen, so a failure costs power and never a picture. */
export async function followSight(): Promise<void> {
    // Rust looks twice a second. A window somebody just picked is in front of them now.
    window.addEventListener('focus', () => setShown(true));

    try {
        await getCurrentWindow().listen<boolean>(EVENT, ({ payload }) => setShown(payload));
    } catch (problem) {
        console.warn('the page cannot tell when nobody sees it', problem);
    }
}
