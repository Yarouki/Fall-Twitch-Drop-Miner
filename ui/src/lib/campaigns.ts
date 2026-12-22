// Which campaigns a game is running: what the games page says about a game on
// the list, and what the search over the whole app offers.

import type { CampaignView, Game } from './api';

/** campaignsForGame returns the campaigns of one game that still have a drop to
 *  earn, in the inventory's own order.
 *
 *  The game is matched by name, not by slug: an event that carries a channel
 *  switching games sets the name and the ID and leaves the slug empty, so a
 *  channel whose game just changed would match nothing until the next refresh.
 *  A name is what both sides always carry. */
export function campaignsForGame(campaigns: CampaignView[], game: string): CampaignView[] {
    const wanted = game.trim().toLowerCase();
    if (wanted === '') {
        return [];
    }

    return campaigns
        .filter((campaign) => (campaign.game?.name ?? '').trim().toLowerCase() === wanted)
        .filter((campaign) => campaign.active || campaign.upcoming)
        .filter((campaign) => campaign.claimed_drops < campaign.total_drops);
}

/** gamesWithDrops returns every game with a drop to earn now and the names of
 *  its campaigns, so a search for either finds the game. The games whose name
 *  starts with `query` come first, then those that contain it, then by name. */
export function gamesWithDrops(campaigns: CampaignView[], query = ''): { game: Game; campaigns: string[] }[] {
    const games = new Map<string, { game: Game; campaigns: string[] }>();
    for (const { game, name, active, claimed_drops, total_drops } of campaigns) {
        if (!active || claimed_drops >= total_drops) {
            continue;
        }
        const known = games.get(game.name);
        games.set(game.name, { game, campaigns: [...(known?.campaigns ?? []), name] });
    }

    const needle = query.trim().toLowerCase();
    const distance = (name: string) => {
        const at = name.toLowerCase().indexOf(needle);

        return at === 0 ? 0 : at > 0 ? 1 : 2;
    };

    return [...games.values()].sort(
        (a, b) => distance(a.game.name) - distance(b.game.name) || a.game.name.localeCompare(b.game.name, 'en'),
    );
}
