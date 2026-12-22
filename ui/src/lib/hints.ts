// What Fall points out by itself: a reward of a wanted game that is about to
// be missed. Wanted means on the priority list, because a hint about each of
// two hundred campaigns is a hint about none.

import type { CampaignView } from './api';
import { SOON_MS } from './dropState';

export interface CampaignHint {
    kind: 'endsSoon' | 'unlinked';
    campaign: CampaignView;
    /** Minutes until the campaign ends. */
    left: number;
}

/** campaignHints returns what to point out, the nearest end first and accounts
 *  that are not linked after that, one per game. */
export function campaignHints(
    campaigns: CampaignView[],
    { mined, now = new Date() }: { mined: string; now?: Date },
): CampaignHint[] {
    const wanted = campaigns.filter(
        (campaign) => campaign.priority && campaign.active && campaign.claimed_drops < campaign.total_drops,
    );
    const left = (campaign: CampaignView) => (new Date(campaign.ends_at).getTime() - now.getTime()) / 60_000;
    const needsLink = (campaign: CampaignView) => !campaign.linked && !campaign.has_badge_or_emote;

    const ending = wanted
        .filter((campaign) => !needsLink(campaign) && campaign.finishable && campaign.id !== mined)
        .filter((campaign) => left(campaign) * 60_000 <= SOON_MS)
        .sort((a, b) => left(a) - left(b));

    const unlinked = new Map<string, CampaignView>();
    for (const campaign of wanted.filter(needsLink)) {
        if (!unlinked.has(campaign.game.name)) {
            unlinked.set(campaign.game.name, campaign);
        }
    }

    return [
        ...ending.map((campaign) => ({ kind: 'endsSoon' as const, campaign, left: left(campaign) })),
        ...[...unlinked.values()].map((campaign) => ({ kind: 'unlinked' as const, campaign, left: left(campaign) })),
    ];
}
