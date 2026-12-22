// The channels the account follows: the pick list for idle channels.

import { useCallback, useEffect, useState } from 'react';

import { api, type FollowedChannel } from './api';
import { faces } from './faces';

export type Followed =
    | { phase: 'loading' }
    | { phase: 'ready'; channels: FollowedChannel[] }
    | { phase: 'failed'; reason: string };

/** useFollowed reads the followed channels. Rust keeps the list for five
 *  minutes and the live marks for one, so a page may ask each time it opens. */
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
            .catch(
                (problem: unknown) =>
                    current &&
                    setFollowed({ phase: 'failed', reason: problem instanceof Error ? problem.message : '' }),
            );

        return () => {
            current = false;
        };
    }, [attempt]);

    const retry = useCallback(() => {
        setFollowed({ phase: 'loading' });
        setAttempt((value) => value + 1);
    }, []);

    return { followed, retry };
}
