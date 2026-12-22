// The name and picture of the signed-in account, as Twitch shows them. The bar
// and the settings both draw it, so one read answers for the whole window.

import { useEffect, useSyncExternalStore } from 'react';

import { api, type Profile } from './api';

/** The wait before a failed read is tried again. */
const RETRY_MS = 60_000;

interface Known {
    login: string;
    profile: Profile;
}

let known: Known | null = null;
// The account whose profile was asked for last. An answer for another one is
// late and counts for nothing.
let wanted = '';
let retry: number | undefined;
const listeners = new Set<() => void>();

async function read(login: string): Promise<void> {
    try {
        const profile = await api.profile();
        if (wanted === login) {
            known = { login, profile };
            listeners.forEach((listener) => listener());
        }
    } catch {
        // `api` logged it. The login stands in for the name until then.
        if (wanted === login) {
            retry = window.setTimeout(() => void read(login), RETRY_MS);
        }
    }
}

function ask(login: string): void {
    if (login === '' || wanted === login) {
        return;
    }

    window.clearTimeout(retry);
    wanted = login;
    void read(login);
}

function subscribe(listener: () => void) {
    listeners.add(listener);

    return () => {
        listeners.delete(listener);
    };
}

/** useProfile returns the profile of `login`, or null until Twitch answered.
 *  The login and its first letter stand in until then, so a failure is not
 *  worth a message. */
export function useProfile(login: string): Profile | null {
    const answer = useSyncExternalStore(subscribe, () => known);

    useEffect(() => ask(login), [login]);

    // The answer names its account, so the picture of the last one never
    // stands beside the name of the next.
    return answer?.login === login ? answer.profile : null;
}
