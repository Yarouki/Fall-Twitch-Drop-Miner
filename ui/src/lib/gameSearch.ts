// The game list on the Games page: the games of the inventory, and while a
// search is typed, every game on Twitch that matches it. A game is named by its
// Twitch display name everywhere, because the miner matches the priority and
// exclude lists by that name.

import type { Game } from './api';

/** Letters a search needs before Twitch is asked. One letter matches half of
 *  Twitch and tells nobody anything. */
export const SEARCH_MIN_CHARS = 2;

/** The pause after the last keystroke before Twitch is asked. */
export const SEARCH_PAUSE_MS = 300;

/** One row of the list: the game, and whether the inventory holds a campaign of it. */
export interface GameRow {
    game: Game;
    hasCampaign: boolean;
}

/** searchable says whether a search is long enough to send to Twitch. */
export function searchable(query: string): boolean {
    return query.trim().length >= SEARCH_MIN_CHARS;
}

const nameKey = (name: string): string => name.trim().toLowerCase();

/** gameRows builds the list. Without a search it is every inventory game. With
 *  one it is the inventory games whose name holds the search, then Twitch's
 *  answer in Twitch's order. A Twitch game the inventory already holds is
 *  listed once, as the inventory's own entry, and keeps its campaign mark. */
export function gameRows(inventory: Game[], found: Game[], query: string): GameRow[] {
    const needle = nameKey(query);
    const byName = new Map(inventory.map((game) => [nameKey(game.name), game]));

    if (needle === '') {
        return inventory.map((game) => ({ game, hasCampaign: true }));
    }

    const rows: GameRow[] = inventory
        .filter((game) => nameKey(game.name).includes(needle))
        .map((game) => ({ game, hasCampaign: true }));
    const listed = new Set(rows.map((row) => nameKey(row.game.name)));

    for (const game of found) {
        const key = nameKey(game.name);
        if (key === '' || listed.has(key)) {
            continue;
        }

        listed.add(key);
        const known = byName.get(key);
        rows.push(known ? { game: known, hasCampaign: true } : { game, hasCampaign: false });
    }

    return rows;
}
