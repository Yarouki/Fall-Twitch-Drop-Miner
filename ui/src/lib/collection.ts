// The claimed rewards as shelves, one per game.

import type { Claim } from './api';

export interface Shelf {
    game: string;
    slug: string;
    /** Newest first. */
    claims: Claim[];
}

/** collectionByGame groups the rewards whose name or game holds the search.
 *  The game with the newest reward stands first. */
export function collectionByGame(claims: Claim[], query = ''): Shelf[] {
    const needle = query.trim().toLowerCase();
    const newest = claims
        .filter((claim) => `${claim.rewards} ${claim.drop_name} ${claim.game}`.toLowerCase().includes(needle))
        .sort((a, b) => new Date(b.claimed_at).getTime() - new Date(a.claimed_at).getTime());
    const shelves = new Map<string, Shelf>();

    for (const claim of newest) {
        const shelf = shelves.get(claim.game) ?? { game: claim.game, slug: claim.game_slug, claims: [] };
        shelves.set(claim.game, { ...shelf, claims: [...shelf.claims, claim] });
    }

    return [...shelves.values()];
}
