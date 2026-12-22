// The idle channel list as the settings edit it: lowercase Twitch logins in
// priority order, picked from the channels the account follows. Rust checks
// every login again when the list is saved.

import type { FollowedChannel, IdleChannelView } from './api';
import type { MessageKey } from '../lang';

/** Most logins the list keeps (fall-model IDLE_CHANNELS_MAX). */
export const IDLE_CHANNELS_MAX = 50;

export type AddResult = { list: string[] } | { error: MessageKey };

/** addIdleChannel appends a login. A login already listed leaves the list as
 *  it is; a full list says so. */
export function addIdleChannel(list: string[], login: string): AddResult {
    const wanted = login.toLowerCase();
    if (list.includes(wanted)) {
        return { list };
    }
    if (list.length >= IDLE_CHANNELS_MAX) {
        return { error: 'idle.full' };
    }

    return { list: [...list, wanted] };
}

/** Whether a channel of the list is live. Fall's own watching is certain. After
 *  that the followed channels know best, and what Fall last saw stands in for a
 *  channel that is not among them. */
export function isLive(channel: FollowedChannel | undefined, seen: IdleChannelView | undefined): boolean {
    return seen?.watching === true || (channel?.live ?? seen?.online === true);
}

/** matchingFollowed keeps the followed channels whose login or name holds the
 *  search, in the order Twitch listed them. */
export function matchingFollowed(followed: FollowedChannel[], query: string): FollowedChannel[] {
    const needle = query.trim().toLowerCase();
    if (needle === '') {
        return followed;
    }

    return followed.filter(
        (channel) => channel.login.includes(needle) || channel.display_name.toLowerCase().includes(needle),
    );
}
