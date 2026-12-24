// What the Drops page shows, and what is searched on it. It lives outside the
// page because the search over the whole app opens it with a game filled in,
// and because coming back to the page should find it as it was left.

import { useSyncExternalStore } from 'react';

import { keepChoice, keptChoice } from './choice';

const VIEWS = ['campaigns', 'collection', 'statistics'] as const;
const VIEW_KEY = 'fall.drops.view';

export type DropsView = (typeof VIEWS)[number];

interface State {
    view: DropsView;
    /** The words typed into the search above the campaigns. */
    query: string;
}

let state: State = { view: keptChoice(VIEW_KEY, VIEWS), query: '' };
const listeners = new Set<() => void>();

function set(next: State): void {
    state = next;
    keepChoice(VIEW_KEY, next.view);
    listeners.forEach((listener) => listener());
}

/** The state as of now. */
export const dropsView = (): State => state;

export function setDropsView(view: DropsView): void {
    set({ ...state, view });
}

/** Shows the campaigns that match `query`, whatever the page showed before. */
export function searchCampaigns(query: string): void {
    set({ view: 'campaigns', query });
}

function subscribe(listener: () => void) {
    listeners.add(listener);

    return () => {
        listeners.delete(listener);
    };
}

/** useDropsView returns the state and draws again when it changes. */
export function useDropsView(): State {
    return useSyncExternalStore(subscribe, dropsView);
}
