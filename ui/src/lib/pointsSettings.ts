// How a change to the points settings reaches Rust: at once for a switch, after
// a pause for a number that is still being typed.

import { useCallback, useEffect, useRef, useState } from 'react';

import { translate } from '../lang';
import { api, type PointsSettings } from './api';
import { useSavedMark } from './saved';
import { track } from './saving';

/** The pause after the last keystroke before a number is saved. */
const TYPING_PAUSE_MS = 600;

export type ApplyPoints = (patch: Partial<PointsSettings>, options?: { typing?: boolean }) => void;

interface Editor {
    settings: PointsSettings;
    apply: ApplyPoints;
    failure: string;
    saved: boolean;
}

/** usePointsSettings holds the settings as the page shows them and saves every
 *  change on its own. */
export function usePointsSettings(initial: PointsSettings): Editor {
    const [settings, setSettings] = useState<PointsSettings>(initial);
    const [failure, setFailure] = useState('');
    const { saved, markSaved } = useSavedMark();
    const pending = useRef<number | null>(null);
    // Each save takes a number, and only the newest answer is drawn, so a slow
    // answer to an older save cannot put an old value back on screen.
    const saves = useRef(0);
    // Patches that wait for a pause in the typing are merged: a second number
    // changed within the pause must not lose the first.
    const queued = useRef<Partial<PointsSettings>>({});
    const waiting = useRef<(() => void) | null>(null);

    // A number typed just before leaving is saved at once.
    useEffect(() => () => waiting.current?.(), []);

    const persist = useCallback(
        async (patch: Partial<PointsSettings>) => {
            const mine = ++saves.current;
            const show = (stored: PointsSettings) => {
                if (mine === saves.current) {
                    // An edit still waiting for its pause stays on screen.
                    setSettings({ ...stored, ...queued.current });
                }
            };

            try {
                show(await api.updatePointsSettings(patch));
                markSaved();
            } catch (problem) {
                setFailure(
                    problem instanceof Error && problem.message !== ''
                        ? problem.message
                        : translate('common.saveFailed'),
                );
                // The control already moved. Put back what Rust still holds.
                try {
                    show(await api.pointsSettings());
                } catch {
                    /* the message above already says the save failed */
                }
            }
        },
        [markSaved],
    );

    const apply: ApplyPoints = (patch, { typing = false } = {}) => {
        setSettings((current) => ({ ...current, ...patch }));
        setFailure('');
        queued.current = { ...queued.current, ...patch };

        if (pending.current !== null) {
            window.clearTimeout(pending.current);
            pending.current = null;
        }

        const flush = () => {
            const patches = queued.current;
            window.clearTimeout(pending.current ?? undefined);
            queued.current = {};
            waiting.current = null;
            track(persist(patches));
        };

        if (typing) {
            waiting.current = flush;
            pending.current = window.setTimeout(flush, TYPING_PAUSE_MS);
        } else {
            flush();
        }
    };

    return { settings, apply, failure, saved };
}
