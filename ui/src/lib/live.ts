// What the miner is doing, read once for the whole window. The bar at the
// bottom, the account, the colour of the game and every page draw from here,
// so two of them can never disagree and a page opens with its content.

import { useEffect, useSyncExternalStore } from 'react';

import { api, type CampaignView, type Claim, type PointsStatus, type Status } from './api';
import { useEvery } from './clock';
import { translate } from '../lang';

/** How often the miner's state and the session are read. */
export const STATUS_POLL_MS = 5000;

/** How often the campaign list is read. It changes with a refresh, and those
 *  run once a minute. */
const CAMPAIGNS_POLL_MS = 30_000;

/** From this many failed reads in a row on, the window says that it is out of
 *  date. One can fail without meaning anything. */
const SILENT_AFTER = 3;

export interface Live {
    status: Status | null;
    points: PointsStatus | null;
    campaigns: CampaignView[] | null;
    claims: Claim[] | null;
    /** Fall has not answered for a while, so the rest may be old. */
    silent: boolean;
}

const nothing: Live = { status: null, points: null, campaigns: null, claims: null, silent: false };

let state = nothing;
// Reads can answer out of order. The newest one owns the screen, so an answer
// that left before a press cannot paint the old state over the new one.
let reads = 0;
let newest: Promise<void> = Promise.resolve();
let failures = 0;
let campaignReads = 0;
let claimsOf: number | null = null;
const listeners = new Set<() => void>();

function publish(change: Partial<Live>) {
    state = { ...state, ...change };
    listeners.forEach((listener) => listener());
}

/** The state as of now, for code outside a component. */
export function live(): Live {
    return state;
}

/** Claims change when a drop completes, so the list follows its counter. */
async function followClaims(total: number): Promise<void> {
    if (claimsOf === total) {
        return;
    }

    claimsOf = total;
    try {
        const { claims } = await api.claims();
        if (claimsOf === total) {
            publish({ claims });
        }
    } catch {
        // The rows on screen are still true. The next poll asks again.
        claimsOf = null;
    }
}

async function readAs(mine: number): Promise<void> {
    // The points are a part of the picture. Without them the miner still shows.
    const [status, points] = await Promise.allSettled([api.status(), api.pointsStatus()]);
    if (mine !== reads) {
        // Overtaken: whoever waits for this read wants to see its effect, and
        // the newer one brings it.
        return newest;
    }
    if (status.status === 'rejected') {
        failures++;
        if (failures >= SILENT_AFTER) {
            publish({ silent: true });
        }
        throw status.reason;
    }

    failures = 0;
    publish({
        status: status.value,
        silent: false,
        ...(points.status === 'fulfilled' ? { points: points.value } : {}),
    });
    void followClaims(status.value.claimed_total);
}

function read(): Promise<void> {
    newest = readAs(++reads);

    return newest;
}

/** Reads the state again. A failed read keeps the last good one. */
export async function refreshLive(): Promise<void> {
    try {
        await read();
    } catch {
        /* `api` logged it, and the next poll asks again */
    }
}

/** Reads the state for a page that is about to open. The first read may fail
 *  out loud: there is nothing older to show. */
export async function primeLive(): Promise<void> {
    if (state.status === null) {
        await read();
    }
}

async function readCampaigns(): Promise<void> {
    const mine = ++campaignReads;
    const { campaigns } = await api.campaigns();
    if (mine === campaignReads) {
        publish({ campaigns });
    }
}

/** Reads the campaign list again. A failed read keeps the last good one. */
export async function refreshCampaigns(): Promise<void> {
    try {
        await readCampaigns();
    } catch {
        /* as above */
    }
}

/** Reads the campaign list for a page that is about to open. */
export async function primeCampaigns(): Promise<void> {
    if (state.campaigns === null) {
        await readCampaigns();
    }
}

/** Forgets everything, for the next account. */
export function resetLive(): void {
    reads++;
    campaignReads++;
    claimsOf = null;
    failures = 0;
    publish(nothing);
}

/** Runs what a control asks for and reads the state at once, so the press is
 *  visible before the next poll. Returns the sentence to show when it failed,
 *  or "". */
export async function act(run: () => Promise<unknown>): Promise<string> {
    try {
        await run();
    } catch (problem) {
        return problem instanceof Error && problem.message !== '' ? problem.message : translate('common.actionFailed');
    }

    await refreshLive();

    return '';
}

/** usePolling keeps the state current while the window is on screen. In the
 *  tray nobody looks, so nothing is read; coming back reads at once. */
export function usePolling(): void {
    useEffect(() => {
        void refreshLive();
        void refreshCampaigns();
    }, []);
    useEvery(STATUS_POLL_MS, () => void refreshLive());
    useEvery(CAMPAIGNS_POLL_MS, () => void refreshCampaigns());
}

function subscribe(listener: () => void) {
    listeners.add(listener);

    return () => {
        listeners.delete(listener);
    };
}

/** useLive returns one part of the state and draws again only when that part
 *  changes. */
export function useLive<Key extends keyof Live>(key: Key): Live[Key] {
    return useSyncExternalStore(subscribe, () => state[key]);
}
