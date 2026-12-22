// The covers of games Fall has seen. The priority list holds names only, and a
// game without a campaign is in no list that carries its cover, so the page
// remembers the cover from the moment it was found.

import { useCallback, useEffect, useSyncExternalStore } from 'react';

import { api, type Game } from './api';
import { useLive } from './live';

const STORAGE_KEY = 'fall.games.art';
/** Games kept; past it the ones seen longest ago go. */
const LIMIT = 400;

const keyOf = (name: string): string => name.trim().toLowerCase();

export interface GameArt {
    /** The game of a name, whatever its case. */
    find: (name: string) => Game | undefined;
    /** Keeps the games that have a cover. */
    remember: (games: Game[]) => void;
    /** All games it holds. A change makes a new map. */
    all: () => ReadonlyMap<string, Game>;
    /** Calls back after every change; the answer ends that. */
    subscribe: (listener: () => void) => () => void;
}

function isGame(value: unknown): value is Game {
    if (typeof value !== 'object' || value === null) {
        return false;
    }

    const { id, name, slug, box_art_url } = value as Record<string, unknown>;

    return [id, name, slug, box_art_url].every((part) => typeof part === 'string');
}

function read(storage: Pick<Storage, 'getItem'>): Game[] {
    try {
        const saved: unknown = JSON.parse(storage.getItem(STORAGE_KEY) ?? '[]');

        return Array.isArray(saved) ? saved.filter(isGame) : [];
    } catch {
        return [];
    }
}

/** createGameArt opens the memory on a storage. */
export function createGameArt(storage: Pick<Storage, 'getItem' | 'setItem'>, limit = LIMIT): GameArt {
    let games = new Map(read(storage).map((game) => [keyOf(game.name), game]));
    const listeners = new Set<() => void>();

    return {
        all: () => games,
        subscribe: (listener) => {
            listeners.add(listener);

            return () => {
                listeners.delete(listener);
            };
        },
        find: (name) => games.get(keyOf(name)),
        remember: (seen) => {
            const fresh = seen.filter((game) => {
                const old = games.get(keyOf(game.name));

                return (
                    keyOf(game.name) !== '' &&
                    game.box_art_url !== '' &&
                    (old?.box_art_url !== game.box_art_url || old.slug !== game.slug)
                );
            });
            if (fresh.length === 0) {
                return;
            }

            const next = new Map(games);
            for (const { id, name, slug, box_art_url } of fresh) {
                next.delete(keyOf(name));
                next.set(keyOf(name), { id, name, slug, box_art_url });
            }
            games = new Map([...next].slice(-limit));
            listeners.forEach((listener) => listener());

            try {
                storage.setItem(STORAGE_KEY, JSON.stringify([...games.values()]));
            } catch {
                // A webview that refuses storage still has the covers until it closes.
            }
        },
    };
}

let shared: GameArt | null = null;

/** The one memory the pages share. */
export function gameArt(): GameArt {
    shared ??= createGameArt(localStorage);

    return shared;
}

// Names already looked up while the window is open, so a name Twitch does not
// know is asked for once.
const asked = new Set<string>();

/** useGameArt returns a lookup from a game's name to its cover and slug. It
 *  learns from the inventory, and asks Twitch once for each of `names` it has
 *  never seen, one after another. */
export function useGameArt(names: string[] = []): (name: string) => Game | undefined {
    const campaigns = useLive('campaigns');
    const games = useSyncExternalStore(gameArt().subscribe, gameArt().all);
    const missing = names.filter((name) => !games.has(keyOf(name))).join('\n');

    useEffect(() => {
        gameArt().remember((campaigns ?? []).map((campaign) => campaign.game));
    }, [campaigns]);

    useEffect(() => {
        let current = true;
        const lookUp = async () => {
            for (const name of missing.split('\n').filter((entry) => entry !== '' && !asked.has(entry))) {
                if (!current) {
                    return;
                }
                asked.add(name);
                try {
                    gameArt().remember((await api.searchGames(name)).games);
                } catch {
                    // Without its cover the game still has its name. The next look
                    // at the inventory asks again.
                    asked.delete(name);

                    return;
                }
            }
        };

        // The inventory answers most names for free, so it goes first.
        if (campaigns) {
            void lookUp();
        }

        return () => {
            current = false;
        };
    }, [campaigns, missing]);

    return useCallback((name: string) => games.get(keyOf(name)), [games]);
}
