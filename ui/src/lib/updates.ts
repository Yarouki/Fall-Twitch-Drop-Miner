// Whether GitHub has a newer version of Fall. It is asked once a day, through
// Rust, and the answer is a line with a link. Nothing is downloaded.

import { useEffect, useSyncExternalStore } from 'react';

import { api } from './api';
import { useEvery, within } from './clock';

const ANSWER_KEY = 'fall.updates';
const SWITCH_KEY = 'fall.updates.on';
const DAY_MS = 24 * 60 * 60 * 1000;
/** How often the window looks whether a day has passed, and the wait after
 *  GitHub did not answer. */
const LOOK_MS = 60 * 60 * 1000;

interface Answer {
    /** The newest version, or "" when there is none. */
    version: string;
    readAt: number;
}

export interface Updates {
    on: () => boolean;
    turn: (on: boolean) => void;
    /** The newest version GitHub named, or "". */
    latest: () => string;
    check: () => Promise<void>;
    subscribe: (listener: () => void) => () => void;
}

/** isNewer compares two versions of three numbers. */
export function isNewer(version: string, than: string): boolean {
    const [a, b] = [version, than].map((text) => text.split('.').map(Number));
    if (a.length !== 3 || b.length !== 3 || [...a, ...b].some(Number.isNaN)) {
        return false;
    }
    const at = a.findIndex((part, index) => part !== b[index]);

    return at >= 0 && a[at] > b[at];
}

function storedAnswer(storage: Pick<Storage, 'getItem'>): Answer {
    try {
        const { version, readAt } = JSON.parse(storage.getItem(ANSWER_KEY) ?? '{}') as Partial<Answer>;
        if (typeof version === 'string' && typeof readAt === 'number') {
            return { version, readAt };
        }
    } catch {
        // Broken or missing: GitHub is asked again.
    }

    return { version: '', readAt: 0 };
}

export function createUpdates(
    storage: Pick<Storage, 'getItem' | 'setItem'>,
    ask: () => Promise<string | null>,
): Updates {
    let answer = storedAnswer(storage);
    let on = true;
    try {
        on = storage.getItem(SWITCH_KEY) !== 'off';
    } catch {
        // Without storage the question stays on.
    }
    let asking = false;
    let failedAt = 0;
    const listeners = new Set<() => void>();

    const keep = (key: string, value: string) => {
        try {
            storage.setItem(key, value);
        } catch {
            // Without storage it holds until the window closes.
        }
        listeners.forEach((listener) => listener());
    };

    return {
        on: () => on,
        turn: (next) => {
            on = next;
            keep(SWITCH_KEY, next ? 'on' : 'off');
        },
        latest: () => (on ? answer.version : ''),
        check: async () => {
            if (!on || asking || within(answer.readAt, DAY_MS) || within(failedAt, LOOK_MS)) {
                return;
            }

            asking = true;
            try {
                answer = { version: (await ask()) ?? '', readAt: Date.now() };
                keep(ANSWER_KEY, JSON.stringify(answer));
            } catch {
                // Rust logged it.
                failedAt = Date.now();
            } finally {
                asking = false;
            }
        },
        subscribe: (listener) => {
            listeners.add(listener);

            return () => {
                listeners.delete(listener);
            };
        },
    };
}

let shared: Updates | null = null;

/** The one memory the window shares. */
export function updates(): Updates {
    shared ??= createUpdates(localStorage, api.latestVersion);

    return shared;
}

/** useNewVersion returns the version to point out, or "" when the running one
 *  is the newest or nobody wants to know. */
export function useNewVersion(running: string): string {
    const latest = useSyncExternalStore(updates().subscribe, updates().latest);

    useEffect(() => void updates().check(), []);
    useEvery(LOOK_MS, () => void updates().check());

    return isNewer(latest, running) ? latest : '';
}

/** useUpdateSwitch returns whether GitHub is asked at all. */
export function useUpdateSwitch(): boolean {
    return useSyncExternalStore(updates().subscribe, updates().on);
}
