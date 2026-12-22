// Whether the interface moves. Windows has a switch for that too, but a person
// can have it off for the desktop and still want Fall to move, so Fall has its
// own. It is on until someone turns it off in the settings. app.css reads it
// from the root element (`data-motion`), Motion from `useMotion`.

import { useSyncExternalStore } from 'react';

const STORAGE_KEY = 'fall.motion';

let on = true;
const listeners = new Set<() => void>();

function publish(next: boolean) {
    on = next;
    document.documentElement.dataset.motion = next ? 'on' : 'off';
    listeners.forEach((listener) => listener());
}

/** Reads the stored choice, once, before the first frame. */
export function applyMotion(): void {
    try {
        publish(localStorage.getItem(STORAGE_KEY) !== 'off');
    } catch {
        publish(true);
    }
}

export function motionOn(): boolean {
    return on;
}

/** Turns the animations on or off, now and for the next start. */
export function setMotion(next: boolean): void {
    publish(next);
    try {
        localStorage.setItem(STORAGE_KEY, next ? 'on' : 'off');
    } catch {
        // Without storage the choice holds until the window closes.
    }
}

function subscribe(listener: () => void) {
    listeners.add(listener);

    return () => {
        listeners.delete(listener);
    };
}

/** useMotion says whether the interface moves. */
export function useMotion(): boolean {
    return useSyncExternalStore(subscribe, motionOn);
}
