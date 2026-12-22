import { useRef, useState } from 'react';

import { Segments } from '../controls';
import { run } from '../PlayButton';
import { ActionButton, textLink } from '../ui';
import { useT, type Translate } from '../../i18n';
import { api, type Status } from '../../lib/api';
import { links } from '../../lib/links';
import { Link } from '../../lib/router';

type First = 'drops' | 'points';

/** The switch between drops and channel points, and beside it the one sentence
 *  that says why Fall does what it does now. */
export default function WhatFirst({
    status,
    listed,
}: {
    status: Status;
    /** How many channels are on the list. */ listed: number;
}) {
    const t = useT();
    // The press, until the status answers with it.
    const [pressed, setPressed] = useState<First | null>(null);
    const presses = useRef(0);
    const sentence = useRef<HTMLParagraphElement>(null);
    const first = pressed ?? (status.points_first ? 'points' : 'drops');

    const change = async (next: First) => {
        const mine = ++presses.current;
        setPressed(next);
        await run(() => api.updatePointsSettings({ points_first: next === 'points' }));
        // A newer press owns the switch until its own answer.
        if (mine === presses.current) {
            setPressed(null);
        }
    };

    const goBack = async () => {
        await run(api.backToDrops);
        // The button goes, and the sentence says what came of it.
        sentence.current?.focus();
    };

    const nothingListed = first === 'points' && listed === 0 && status.watch_mode !== 'points';
    // Under the switch "Drops", a stream that comes before them has its own way back.
    const back =
        first === 'drops' &&
        status.queue_total > 0 &&
        (status.watch_reason === 'by_hand' || status.watch_reason === 'before_drops');

    return (
        <div className="mb-8 flex min-h-9 items-center gap-4">
            <Segments
                value={first}
                onChange={(next) => void change(next)}
                label={t('first.label')}
                options={[
                    { value: 'drops', label: t('first.drops') },
                    { value: 'points', label: t('first.points') },
                ]}
            />
            {status.stopped || status.state === 'error' ? null : (
                <p ref={sentence} tabIndex={-1} className="min-w-0 rounded text-pretty text-ink-soft">
                    {nothingListed ? (
                        <>
                            {t('first.noList')}{' '}
                            <Link href={links.points} className={`font-medium text-ink ${textLink}`}>
                                {t('first.choose')}
                            </Link>
                        </>
                    ) : pressed ? (
                        line(first, t)
                    ) : (
                        reason(status, t)
                    )}
                </p>
            )}
            {back ? <ActionButton label={t('first.back')} className="ml-auto shrink-0" onClick={goBack} /> : null}
        </div>
    );
}

const line = (first: First, t: Translate): string => t(first === 'points' ? 'first.pointsLine' : 'first.dropsLine');

function reason(status: Status, t: Translate): string {
    const drops = status.queue_total > 0;

    switch (status.watch_reason) {
        case 'by_hand':
            return t(status.points_first ? 'first.byHandList' : drops ? 'first.byHand' : 'first.started');
        case 'before_drops':
            return drops ? t('first.beforeDrops', { name: status.channel?.display_name ?? '' }) : t('first.idle');
        case 'idle':
            return t('first.idle');
        case 'gap':
            return t(status.watch_mode === 'drops' ? 'first.gap' : 'first.noneLive');
        case 'drop_by_hand':
            return t('first.dropByHand');
        default:
            return line(status.points_first ? 'points' : 'drops', t);
    }
}
