// What one icon says about a drop. A drop can be several things at once, so
// the order below is the order of what a person needs to know first.

import type { IconName } from '../components/icons';
import type { MessageKey } from '../lang';
import type { Campaign, CampaignView, Drop } from './api';

export type DropState =
    | 'claimed'
    | 'mining'
    | 'resting'
    | 'ended'
    | 'unlinked'
    | 'tooLate'
    | 'gift'
    | 'waits'
    | 'upcoming'
    | 'endsSoon'
    | 'open'
    | 'skipped'
    | 'badgesOff';

/** What counts as "ends soon". */
export const SOON_MS = 24 * 60 * 60 * 1000;

/** The part of a campaign the state depends on. The campaign being mined comes
 *  without the two flags, and it always runs. */
export type CampaignFacts = Pick<Campaign, 'linked' | 'has_badge_or_emote' | 'finishable' | 'drops' | 'ends_at'> & {
    active?: boolean;
    upcoming?: boolean;
};

interface Facts {
    /** The ID of the drop Fall earns now, or "". */
    minedDrop?: string;
    /** Fall is paused or has a problem, so nothing is being earned. */
    resting?: boolean;
    now?: Date;
}

/** dropState returns the first thing that is true about a drop. */
export function dropState(
    drop: Drop,
    campaign: CampaignFacts,
    { minedDrop = '', resting = false, now = new Date() }: Facts = {},
): DropState {
    if (drop.claimed) {
        return 'claimed';
    }
    if (drop.id === minedDrop && minedDrop !== '') {
        return resting ? 'resting' : 'mining';
    }
    if (campaign.active === false && campaign.upcoming !== true) {
        return 'ended';
    }
    // A badge or an emote goes to the Twitch account itself.
    if (!campaign.linked && !campaign.has_badge_or_emote) {
        return 'unlinked';
    }
    if (drop.required_minutes <= 0) {
        return 'gift';
    }
    if (campaign.upcoming) {
        return 'upcoming';
    }
    if (!campaign.finishable) {
        return 'tooLate';
    }
    if (campaign.drops.some((other) => drop.precondition_ids.includes(other.id) && !other.claimed)) {
        return 'waits';
    }

    // Twitch sometimes gives a drop a longer window than its campaign.
    const end = Math.min(new Date(drop.ends_at).getTime(), new Date(campaign.ends_at).getTime());

    return end - now.getTime() <= SOON_MS ? 'endsSoon' : 'open';
}

/** campaignState returns what the whole campaign wears: the state its first open
 *  drop is in, unless the person or a setting keeps Fall away from it. */
export function campaignState(
    campaign: CampaignView,
    { badges = true, ...facts }: Facts & { /** Campaigns for a badge or an emote count too. */ badges?: boolean } = {},
): DropState {
    const mined = campaign.drops.find((drop) => drop.id === facts.minedDrop);
    const open = mined ?? campaign.drops.find((drop) => !drop.claimed && drop.required_minutes > 0);
    if (!open) {
        return 'claimed';
    }

    const state = dropState(open, campaign, facts);
    if (state === 'claimed' || state === 'mining' || state === 'resting' || state === 'ended') {
        return state;
    }
    if (campaign.excluded) {
        return 'skipped';
    }

    return campaign.has_badge_or_emote && !badges ? 'badgesOff' : state;
}

/** How each state looks. An open drop needs no mark. */
export const dropMarks: Record<DropState, { icon: IconName | null; label: MessageKey; look: string }> = {
    claimed: { icon: 'check', label: 'drop.claimed', look: 'text-success' },
    mining: { icon: 'play', label: 'drop.mining', look: 'text-accent' },
    resting: { icon: 'pause', label: 'drop.resting', look: 'text-ink-soft' },
    ended: { icon: null, label: 'drop.ended', look: 'text-ink-faint' },
    unlinked: { icon: 'unlinked', label: 'drop.unlinked', look: 'text-warn' },
    tooLate: { icon: 'tooLate', label: 'drop.tooLate', look: 'text-danger' },
    gift: { icon: 'drops', label: 'drop.gift', look: 'text-ink-faint' },
    waits: { icon: 'waits', label: 'drop.waits', look: 'text-ink-faint' },
    upcoming: { icon: null, label: 'drop.upcoming', look: 'text-ink-faint' },
    endsSoon: { icon: 'endsSoon', label: 'drop.endsSoon', look: 'text-warn' },
    open: { icon: null, label: 'drop.open', look: 'text-ink-faint' },
    skipped: { icon: 'ban', label: 'drop.skipped', look: 'text-ink-faint' },
    badgesOff: { icon: 'ban', label: 'drop.badgesOff', look: 'text-ink-faint' },
};

/** What a drop gives, or its own name when Twitch names no reward. */
export function rewardName(drop: Drop): string {
    return drop.benefits.map((benefit) => benefit.name).join(', ') || drop.name;
}
