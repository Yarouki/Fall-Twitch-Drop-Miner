// The inventory's filters. The status picks one kind of campaign; the two
// toggles narrow any kind further; the search narrows by name. All of them
// hold at once, so "linked and upcoming" is the upcoming status with the
// linked toggle on.

import type { CampaignView } from './api';

export type StatusFilter = 'active' | 'upcoming' | 'unlinked' | 'excluded' | 'ended' | 'finished' | 'all';

/** The two toggles, kept on this computer between starts. */
export interface InventoryToggles {
    linkedOnly: boolean;
    priorityOnly: boolean;
}

export interface CampaignFilters extends InventoryToggles {
    status: StatusFilter;
    query: string;
}

/** The storage key of the toggles. */
export const inventoryTogglesKey = 'fall.inventory.toggles';

const noToggles: InventoryToggles = { linkedOnly: false, priorityOnly: false };

const isFinished = (campaign: CampaignView): boolean =>
    campaign.total_drops > 0 && campaign.claimed_drops >= campaign.total_drops;

function matchesStatus(campaign: CampaignView, status: StatusFilter): boolean {
    switch (status) {
        case 'active':
            return campaign.active;
        case 'upcoming':
            return campaign.upcoming;
        case 'unlinked':
            return !campaign.linked && !campaign.has_badge_or_emote;
        case 'excluded':
            return campaign.excluded;
        case 'ended':
            return !campaign.active && !campaign.upcoming;
        case 'finished':
            return isFinished(campaign);
        case 'all':
            return true;
    }
}

/** filterCampaigns keeps the campaigns every filter allows, in the order Rust
 *  sent them. The order is Rust's rule, so filtering never sorts. */
export function filterCampaigns(campaigns: CampaignView[], filters: CampaignFilters): CampaignView[] {
    const needle = filters.query.trim().toLowerCase();

    return campaigns.filter((campaign) => {
        if (!matchesStatus(campaign, filters.status)) {
            return false;
        }
        if (filters.linkedOnly && !campaign.linked) {
            return false;
        }
        // Rust says whether the game is on the priority list, matched as the
        // ranking matches it, so the page does not compare names again.
        if (filters.priorityOnly && !campaign.priority) {
            return false;
        }
        if (needle === '') {
            return true;
        }

        return (
            campaign.name.toLowerCase().includes(needle) || (campaign.game?.name ?? '').toLowerCase().includes(needle)
        );
    });
}

/** readInventoryToggles reads the saved toggles. Anything unreadable is off. */
export function readInventoryToggles(storage: Pick<Storage, 'getItem'> = localStorage): InventoryToggles {
    try {
        const saved: unknown = JSON.parse(storage.getItem(inventoryTogglesKey) ?? 'null');
        if (typeof saved !== 'object' || saved === null) {
            return noToggles;
        }

        const { linkedOnly, priorityOnly } = saved as Record<string, unknown>;

        return { linkedOnly: linkedOnly === true, priorityOnly: priorityOnly === true };
    } catch {
        return noToggles;
    }
}

/** saveInventoryToggles keeps the toggles for the next start. A webview that
 *  refuses storage still applies them for this session. */
export function saveInventoryToggles(
    toggles: InventoryToggles,
    storage: Pick<Storage, 'setItem'> = localStorage,
): void {
    try {
        storage.setItem(inventoryTogglesKey, JSON.stringify(toggles));
    } catch {
        // Storage refused: the toggles still apply until the window closes.
    }
}
