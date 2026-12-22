// The introduction after the first sign-in. It opens by itself once, and the
// help page opens it again.

import { useSyncExternalStore } from 'react';

const STORAGE_KEY = 'fall.intro';

function seen(): boolean {
    try {
        return localStorage.getItem(STORAGE_KEY) === 'seen';
    } catch {
        // Without storage it would come back at every start, and that is worse
        // than never seeing it: the help page has it too.
        return true;
    }
}

let open: boolean | null = null;
const listeners = new Set<() => void>();

/** Whether the introduction is on screen, for code outside a component. */
export const introIsOpen = (): boolean => (open ??= !seen());

function publish(next: boolean) {
    open = next;
    listeners.forEach((listener) => listener());
}

export function openIntro(): void {
    publish(true);
}

/** Closes the introduction for good, finished or skipped. */
export function closeIntro(): void {
    try {
        localStorage.setItem(STORAGE_KEY, 'seen');
    } catch {
        // It stays closed until the window closes.
    }
    publish(false);
}

function subscribe(listener: () => void) {
    listeners.add(listener);

    return () => {
        listeners.delete(listener);
    };
}

/** useIntro says whether the introduction is on screen. */
export function useIntro(): boolean {
    return useSyncExternalStore(subscribe, introIsOpen);
}
