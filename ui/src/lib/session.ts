// Whether the window shows the app or the sign-in screen. Rust's sign-in facts
// are the one source: the store below only remembers the last answer, so every
// component that asks sees the same session.

import { useSyncExternalStore } from 'react';

import type { MessageKey } from '../lang';
import { signOutNotice } from './account';
import { api, type SignInInfo } from './api';
import { links } from './links';
import { resetLive } from './live';
import { router } from './router';

/** What the window is drawn for. `loading` lasts until Rust first answers, and
 *  carries the reason when a read failed before that. */
export type Session =
    | { phase: 'loading'; problem?: string }
    | { phase: 'signedOut'; rejected: boolean }
    | { phase: 'signedIn' };

/** sessionOf reads Rust's answer. A token Twitch refused keeps its row, so the
 *  rejection is reported apart from a missing token. */
export function sessionOf(info: SignInInfo): Session {
    if (info.signed_in) {
        return { phase: 'signedIn' };
    }

    return { phase: 'signedOut', rejected: info.token_rejected };
}

let current: Session = { phase: 'loading' };
// Each read takes a number, and a settled sign-in or sign-out takes one too, so
// a poll that left before the change cannot put the old session back.
let asks = 0;
// Rust stores the token before the sign-in command answers, so a poll in that
// gap would open the app on a page loaded while signed out.
let signingIn = false;
let reading = false;
const listeners = new Set<() => void>();

function publish(next: Session) {
    // The next account must not open on what the last one was mining.
    if (next.phase === 'signedOut' && current.phase !== 'signedOut') {
        resetLive();
    }
    current = next;
    listeners.forEach((listener) => listener());
}

/** Asks Rust for the session. A failed read keeps the last answer, or names
 *  the failure while there is none yet; the next poll asks again. */
export async function refreshSession(): Promise<void> {
    const mine = ++asks;

    try {
        const info = await api.signIn();
        if (mine === asks && !signingIn) {
            publish(sessionOf(info));
        }
    } catch (problem) {
        console.error('reading the sign-in state failed', problem);
        if (mine === asks && current.phase === 'loading') {
            publish({ phase: 'loading', problem: problem instanceof Error ? problem.message : String(problem) });
        }
    }
}

/** One poll tick. A read still on its way is left to finish, so a slow answer
 *  is never replaced by the next tick before it lands. */
export async function pollSession(): Promise<void> {
    if (reading) {
        return;
    }

    reading = true;
    try {
        await refreshSession();
    } finally {
        reading = false;
    }
}

/** Sets the session a command has just proved, without waiting for a poll. */
export function settleSession(next: Session): void {
    asks++;
    publish(next);
}

/** Opens Twitch's sign-in window and, once Fall holds a working token, loads the
 *  now page and shows the app. The page is loaded first, so the window never
 *  draws a page that was loaded while signed out. Returns the login. */
export async function signInWithTwitch(): Promise<string> {
    signingIn = true;

    try {
        const result = await api.signInWithTwitch();
        // What was read while signed out says that nothing is going on.
        resetLive();
        await router.visit(links.now);
        settleSession({ phase: 'signedIn' });

        return result.login;
    } finally {
        signingIn = false;
    }
}

/** Signs out and shows the sign-in screen. Returns the warning to show when
 *  Twitch did not confirm the revoke. */
export async function signOut(): Promise<MessageKey | null> {
    const result = await api.logout();
    settleSession({ phase: 'signedOut', rejected: false });

    return signOutNotice(result);
}

function subscribe(listener: () => void) {
    listeners.add(listener);

    return () => {
        listeners.delete(listener);
    };
}

const snapshot = () => current;

/** useSession returns the session the window is drawn for. */
export function useSession(): Session {
    return useSyncExternalStore(subscribe, snapshot);
}
