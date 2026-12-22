import { useRef, useState } from 'react';

import { GameLink } from '../GameLink';
import { Icon } from '../icons';
import { run } from '../PlayButton';
import SortableList from '../SortableList';
import { Empty, Equalizer, GameCover, IconAction, Section, SkeletonRows, rowMeta, rowName } from '../ui';
import { useT } from '../../i18n';
import { pluralKey, type MessageKey } from '../../lang';
import { api, type QueueEntry, type Status } from '../../lib/api';
import { duration, stamp } from '../../lib/format';
import { focusRow } from '../../lib/focus';
import { links } from '../../lib/links';
import { priorityAfterMove } from '../../lib/queueOrder';
import { Link } from '../../lib/router';
import { isWatching } from '../../lib/status';

/** The words for the reason Fall kept a game that is not the first. A reason
 *  this version does not know prints nothing. */
const holds: Partial<Record<string, MessageKey>> = {
    manual: 'queue.holdManual',
    no_channel: 'queue.holdNoChannel',
    slack_margin: 'queue.holdSlack',
    deadline: 'queue.holdDeadline',
};

/** From this many spare minutes on, a campaign is in no hurry and the row does
 *  not say so. */
const PLENTY = 24 * 60;

/** The games in the order Fall works through them. A drag writes the priority
 *  list; a pin marks the games on it and takes them off again. */
export default function UpNext({ status, fetching }: { status: Status; fetching: boolean }) {
    const t = useT();
    const { queue, queue_total: total, settings } = status;
    // The order after a drag, until the status answers with it.
    const [order, setOrder] = useState<string[] | null>(null);
    const byGame = new Map(queue.map((entry) => [entry.game, entry]));
    const games = queue.map((entry) => entry.game);
    const shown = order
        ? [...order.filter((game) => byGame.has(game)), ...games.filter((game) => !order.includes(game))]
        : games;

    // The priority list on its way to Rust. The next change builds on it and not
    // on the status, which does not know it yet.
    const sent = useRef<string[] | null>(null);
    const saves = useRef<Promise<void>>(Promise.resolve());

    const save = (priority: string[]): Promise<void> => {
        sent.current = priority;
        saves.current = saves.current.then(async () => {
            // A newer list holds this change too.
            if (sent.current !== priority) {
                return;
            }

            // This ends once a status with the new order is on screen.
            await run(() => api.updateSettings({ priority }));
            if (sent.current === priority) {
                sent.current = null;
                setOrder(null);
            }
        });

        return saves.current;
    };

    const move = (next: string[], moved: string) => {
        setOrder(next);
        void save(priorityAfterMove(sent.current ?? settings.priority, next, moved));
    };

    const unpin = (game: string) => save((sent.current ?? settings.priority).filter((name) => name !== game));

    return (
        <Section title={t('queue.title')} hint={queue.length > 1 ? t('queue.hint') : undefined}>
            {queue.length === 0 && fetching ? (
                <SkeletonRows rows={4} className="pt-2" />
            ) : queue.length === 0 ? (
                <Empty title={t('queue.empty')} hint={t('queue.emptyHint')} />
            ) : (
                <SortableList items={shown} onChange={move} label={t('queue.title')}>
                    {(game) => {
                        const entry = byGame.get(game);

                        return entry ? <Row entry={entry} status={status} onUnpin={() => unpin(game)} /> : null;
                    }}
                </SortableList>
            )}

            {total > queue.length ? (
                <Link
                    href={links.drops}
                    className="mt-1 inline-block py-1.5 text-ink-faint transition-colors hover:text-ink"
                >
                    {t(pluralKey('queue.more', total - queue.length), { count: total - queue.length })}
                </Link>
            ) : null}
        </Section>
    );
}

function Row({ entry, status, onUnpin }: { entry: QueueEntry; status: Status; onUnpin: () => Promise<void> }) {
    const t = useT();
    const hold = entry.mining ? holds[status.hold_reason] : undefined;
    const spare = entry.slack_minutes;

    return (
        <div className="flex items-center gap-3 py-2">
            <GameCover url={entry.box_art_url} />
            <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                    <p className={rowName}>
                        <GameLink name={entry.game} slug={entry.game_slug} />
                    </p>
                    {entry.mining ? <Equalizer moving={isWatching(status)} /> : null}
                </div>
                <p className={rowMeta} title={t('drop.ends', { time: stamp(entry.ends_at) })}>
                    {hold
                        ? t(hold)
                        : entry.campaigns > 1
                          ? t('queue.andMore', { name: entry.name, count: entry.campaigns - 1 })
                          : entry.name}
                </p>
            </div>
            <div className="shrink-0 text-right">
                <p className="text-ink-soft">{t('now.left', { time: duration(entry.remaining_minutes, t) })}</p>
                {spare === null || spare >= PLENTY ? null : (
                    <p
                        className={`flex items-center justify-end gap-1.5 text-meta ${spare < 0 ? 'font-medium text-danger' : 'text-ink-faint'}`}
                    >
                        {spare < 0 ? <Icon name="tooLate" className="size-3.5" /> : null}
                        {t(spare < 0 ? 'queue.short' : 'queue.spare', { time: duration(Math.abs(spare), t) })}
                    </p>
                )}
            </div>
            <span className="grid w-8 shrink-0 place-items-center">
                {entry.priority_rank > 0 ? (
                    <IconAction
                        icon="pin"
                        label={t('queue.unpin', { name: entry.game })}
                        hint={t('queue.unpinHint', { place: entry.priority_rank })}
                        look="size-8 rounded-lg text-ink-soft hover:bg-hover hover:text-ink"
                        iconClass="size-4 fill-current"
                        onClick={(event) => {
                            focusRow(event.currentTarget);

                            return onUnpin();
                        }}
                    />
                ) : null}
            </span>
        </div>
    );
}
