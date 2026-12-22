// The two lists of the games page, the order and the games never mined, and how
// a change to them reaches Rust.

import { useEffect, useRef, useState } from 'react';

import { translate } from '../lang';
import { api, type Settings } from './api';
import { refreshLive } from './live';
import { useSavedMark } from './saved';
import { track } from './saving';

/** The pause after the last change before the lists are saved, so adding three
 *  games costs one request. */
const SAVE_PAUSE_MS = 450;

interface GameLists {
    priority: string[];
    exclude: string[];
    failure: string;
    saved: boolean;
    /** Puts a game on the order, or takes it off. */
    toggleWanted: (name: string) => void;
    /** Marks a game as never mined, or takes the mark off. */
    toggleExcluded: (name: string) => void;
    reorder: (next: string[]) => void;
}

/** useGameLists holds the lists as the page shows them. A change is the save:
 *  there is no button for it. */
export function useGameLists(initial: Pick<Settings, 'priority' | 'exclude'>): GameLists {
    const [priority, setPriority] = useState(initial.priority);
    const [exclude, setExclude] = useState(initial.exclude);
    const [failure, setFailure] = useState('');
    const { saved, markSaved } = useSavedMark();
    // Each save takes a number, and only the newest one may draw its answer or
    // put Rust's lists back after a failure.
    const pending = useRef<number | null>(null);
    const saves = useRef(0);
    const waiting = useRef<(() => void) | null>(null);

    // A change made just before leaving is saved at once.
    useEffect(() => () => waiting.current?.(), []);

    const save = async (mine: number, nextPriority: string[], nextExclude: string[]) => {
        try {
            // Only the two lists this page owns: the rest would go back as a
            // stale copy.
            await api.updateSettings({ priority: nextPriority, exclude: nextExclude });
            if (mine === saves.current) {
                markSaved();
            }
            void refreshLive();
        } catch (problem) {
            if (mine !== saves.current) {
                return;
            }

            setFailure(
                problem instanceof Error && problem.message !== '' ? problem.message : translate('common.saveFailed'),
            );
            // The page moved before Rust agreed. Show what Rust holds.
            try {
                const stored = await api.settings();
                if (mine === saves.current) {
                    setPriority(stored.priority);
                    setExclude(stored.exclude);
                }
            } catch {
                /* the message above already says the save failed */
            }
        }
    };

    const commit = (nextPriority: string[], nextExclude: string[]) => {
        setPriority(nextPriority);
        setExclude(nextExclude);
        setFailure('');

        if (pending.current !== null) {
            window.clearTimeout(pending.current);
        }

        const mine = ++saves.current;
        const send = () => {
            window.clearTimeout(pending.current ?? undefined);
            waiting.current = null;
            track(save(mine, nextPriority, nextExclude));
        };
        waiting.current = send;
        pending.current = window.setTimeout(send, SAVE_PAUSE_MS);
    };

    const without = (list: string[], name: string) => list.filter((entry) => entry !== name);

    // A game cannot be both wanted and excluded, so one list takes it off the
    // other.
    return {
        priority,
        exclude,
        failure,
        saved,
        toggleWanted: (name) =>
            commit(priority.includes(name) ? without(priority, name) : [...priority, name], without(exclude, name)),
        toggleExcluded: (name) =>
            exclude.includes(name)
                ? commit(priority, without(exclude, name))
                : commit(without(priority, name), [...exclude, name]),
        reorder: (next) => commit(next, exclude),
    };
}
