// The channels the account follows: the pick list for the points channels, and
// who of them is live.

import { useCallback, useEffect, useState } from 'react';

import { api, type FollowedChannel } from './api';
import { useEvery } from './clock';
import { faces } from './faces';

export type Followed =
    | { phase: 'loading' }
    | { phase: 'ready'; channels: FollowedChannel[] }
    | { phase: 'failed'; reason: string };

/** How often the live marks are read again. Rust keeps them for a minute, so a
 *  read has to come a little later to bring new ones. */
const RELOAD_MS = 65_000;

/** useFollowed reads the followed channels and keeps their live marks current
 *  while the window is on screen. Rust keeps the list for five minutes and the
 *  marks for one, so a page may ask each time it opens. */
export function useFollowed(): { followed: Followed; retry: () => void } {
    const [followed, setFollowed] = useState<Followed>({ phase: 'loading' });
    const [attempt, setAttempt] = useState(0);

    useEffect(() => {
        let current = true;

        api.followedChannels()
            .then((answer) => {
                faces().remember(answer.channels);
                if (current) {
                    setFollowed({ phase: 'ready', channels: answer.channels });
                }
            })
            .catch((problem: unknown) => {
                if (current) {
                    const reason = problem instanceof Error ? problem.message : '';
                    // A list that is there stays: the next read asks again.
                    setFollowed((last) => (last.phase === 'ready' ? last : { phase: 'failed', reason }));
                }
            });

        return () => {
            current = false;
        };
    }, [attempt]);

    useEvery(RELOAD_MS, () => setAttempt((value) => value + 1));

    const retry = useCallback(() => {
        setFollowed({ phase: 'loading' });
        setAttempt((value) => value + 1);
    }, []);

    return { followed, retry };
}
