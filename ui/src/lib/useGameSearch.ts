import { useEffect, useState } from 'react';

import { api, type Game } from './api';
import { gameArt } from './gameArt';
import { SEARCH_PAUSE_MS, searchable } from './gameSearch';

export type Search =
    | { phase: 'idle' }
    | { phase: 'searching' }
    | { phase: 'done' }
    | { phase: 'failed'; reason: string };

/** The search over every game on Twitch. It waits for a pause in the typing.
 *  An answer names the search it is for, so a slow one to an older search is
 *  never drawn under a newer one. */
export function useGameSearch(query: string): { found: Game[]; search: Search } {
    const wanted = query.trim();
    const [answer, setAnswer] = useState<{ query: string; games: Game[]; failure: string | null } | null>(null);

    useEffect(() => {
        if (!searchable(wanted)) {
            return;
        }

        let current = true;
        const show = (games: Game[], failure: string | null) => {
            if (current) {
                setAnswer({ query: wanted, games, failure });
            }
        };
        const timer = window.setTimeout(async () => {
            try {
                const { games } = await api.searchGames(wanted);
                gameArt().remember(games);
                show(games, null);
            } catch (problem) {
                show([], problem instanceof Error ? problem.message : '');
            }
        }, SEARCH_PAUSE_MS);

        return () => {
            current = false;
            window.clearTimeout(timer);
        };
    }, [wanted]);

    if (!searchable(wanted)) {
        return { found: [], search: { phase: 'idle' } };
    }
    if (answer?.query !== wanted) {
        return { found: [], search: { phase: 'searching' } };
    }

    return {
        found: answer.games,
        search: answer.failure === null ? { phase: 'done' } : { phase: 'failed', reason: answer.failure },
    };
}
