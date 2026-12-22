// What the status poll says about the miner beyond its state chip.

import type { Status } from './api';

/** Rust sends the zero time for a heartbeat or refresh that never happened, so
 *  any stamp before this year is read as "never". */
const FIRST_REAL_YEAR = 2000;

/** Whether a stamp names a moment that happened. A missing, broken or zero
 *  stamp did not. */
export function happened(value: string | null | undefined): value is string {
    if (!value) {
        return false;
    }

    const at = new Date(value);

    return !Number.isNaN(at.getTime()) && at.getUTCFullYear() >= FIRST_REAL_YEAR;
}

/** Fall mines from launch, so until the first inventory arrives an empty card
 *  means "still fetching", not "nothing to earn". A stopped, failed or
 *  signed-out miner has its own look and is left out. */
export function awaitingFirstInventory(
    status: Pick<Status, 'signed_in' | 'stopped' | 'state' | 'last_refresh'>,
): boolean {
    return status.signed_in && !status.stopped && status.state !== 'error' && !happened(status.last_refresh);
}

/** Whether Fall watches this channel for its points now. */
export function collectsPointsOn(status: Pick<Status, 'watch_mode' | 'channel'>, login: string): boolean {
    return status.watch_mode === 'points' && status.channel?.login.toLowerCase() === login;
}

/** Whether Fall watches a channel now. The refresh that comes every minute
 *  counts too: the beats go on while Twitch answers, so nothing on the page
 *  should stop for it. A refresh after a problem does not, because Fall is
 *  still finding out whether Twitch answers at all. */
export function isWatching(status: Pick<Status, 'state' | 'stopped' | 'channel' | 'last_error'>): boolean {
    return (
        !status.stopped &&
        status.channel?.online === true &&
        (status.state === 'watching' || (status.state === 'fetching' && status.last_error === ''))
    );
}
