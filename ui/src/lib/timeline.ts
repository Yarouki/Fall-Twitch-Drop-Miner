// Where the drops of a campaign sit on its minute line. Most campaigns count
// one stretch of watching for every drop at once; some make a drop wait for
// another, and then its own minutes start only when that one is done.

import type { Drop } from './api';

/** One spot on the line: the rewards that are ready at the same minute. */
export interface Mark {
    /** Minutes of watching from the start of the campaign. */
    at: number;
    drops: Drop[];
    /** Every reward of the spot is claimed. */
    claimed: boolean;
}

export interface CampaignTimeline {
    total: number;
    /** Minutes watched so far, on the same line as the marks. */
    now: number;
    marks: Mark[];
}

/** The `minutes` of a drop after those of the drops it waits for. Drops count at
 *  the same time, so of several waits the longest decides. `path` ends a circle
 *  of drops that wait for each other. */
function withWaits(drop: Drop, byId: Map<string, Drop>, minutes: (drop: Drop) => number, path: string[] = []): number {
    const waits = drop.precondition_ids
        .filter((id) => !path.includes(id) && id !== drop.id)
        .map((id) => byId.get(id))
        .filter((before) => before !== undefined)
        .map((before) => withWaits(before, byId, minutes, [...path, drop.id]));

    return Math.max(0, ...waits) + minutes(drop);
}

const required = (drop: Drop): number => drop.required_minutes;
const open = (drop: Drop): number => Math.max(0, drop.required_minutes - drop.current_minutes);

const idsOf = (drops: Drop[]): Map<string, Drop> => new Map(drops.map((drop) => [drop.id, drop]));

/** minutesLeft returns how long to watch until `drop` is ready, the drops that
 *  have to be done before it included. `drops` are those of its campaign. */
export function minutesLeft(drop: Drop, drops: Drop[]): number {
    // A drop that is done holds nothing up, whatever it waited for itself.
    const ahead = idsOf(drops.filter((other) => !other.claimed));

    return drop.claimed ? 0 : withWaits(drop, ahead, open);
}

/** campaignTimeline lays the drops of one campaign out on a line. A drop that
 *  asks for no minutes (a gift for a subscription, say) cannot be watched for
 *  and is left out. */
export function campaignTimeline(drops: Drop[]): CampaignTimeline {
    const byId = idsOf(drops);
    const marks = new Map<number, Drop[]>();
    let now = 0;

    for (const drop of drops.filter((item) => item.required_minutes > 0)) {
        const at = withWaits(drop, byId, required);
        marks.set(at, [...(marks.get(at) ?? []), drop]);

        if (drop.claimed) {
            now = Math.max(now, at);
        } else if (drop.current_minutes > 0) {
            now = Math.max(now, at - Math.max(0, drop.required_minutes - drop.current_minutes));
        }
    }

    const ordered = [...marks]
        .sort(([a], [b]) => a - b)
        .map(([at, group]) => ({ at, drops: group, claimed: group.every((drop) => drop.claimed) }));

    return { total: ordered.at(-1)?.at ?? 0, now, marks: ordered };
}

/** placeMarks turns minutes into places from 0 to 1. Every mark keeps at least
 *  `gap` to its neighbours, so two rewards a minute apart do not cover each
 *  other; a mark with room stays at its true place. The last mark is the end
 *  of the line. */
export function placeMarks(minutes: number[], total: number, gap: number): number[] {
    if (minutes.length === 0 || total <= 0) {
        return [];
    }
    if (gap * minutes.length >= 1) {
        return minutes.map((_, index) => (index + 1) / minutes.length);
    }

    // Forward: nobody closer than the gap to the one before. Backward: nobody
    // past the room the ones behind it need.
    const forward: number[] = [];
    for (const minute of minutes) {
        forward.push(Math.max(minute / total, (forward.at(-1) ?? 0) + gap));
    }

    return forward.map((value, index) => Math.min(value, 1 - (minutes.length - 1 - index) * gap));
}

/** place finds a minute between the marks around it, so the filled part of the
 *  line always ends on the right side of a mark that was moved for room. */
export function place(minute: number, minutes: number[], places: number[]): number {
    let fromMinute = 0;
    let fromPlace = 0;

    for (const [index, toMinute] of minutes.entries()) {
        const toPlace = places[index] ?? 1;
        if (minute < toMinute) {
            const share = (Math.max(minute, 0) - fromMinute) / (toMinute - fromMinute);

            return fromPlace + share * (toPlace - fromPlace);
        }
        fromMinute = toMinute;
        fromPlace = toPlace;
    }

    return minutes.length === 0 ? 0 : 1;
}
