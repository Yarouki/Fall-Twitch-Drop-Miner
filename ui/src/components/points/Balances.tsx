import { useEffect, useState } from 'react';

import { BalanceLine } from '../charts';
import { Segments } from '../controls';
import ChannelPicture from '../ChannelPicture';
import { Empty, Notice, ShowMore, SkeletonRows, rowMeta, rowName, textLink } from '../ui';
import { useT } from '../../i18n';
import type { MessageKey } from '../../lang';
import { api, type BalancePoint, type ChannelBalanceView, type ChannelFace } from '../../lib/api';
import { useNow } from '../../lib/clock';
import { useFaces, type ChannelRef } from '../../lib/faces';
import { elapsed, exactCount, formatCount, stamp } from '../../lib/format';
import { twitchChannelURL } from '../../lib/twitch';

/** The channels the list draws before it asks to be opened. */
const PREVIEW = 9;

const ranges = ['1', '7', '30'] as const;
type Range = (typeof ranges)[number];

const rangeLabels: Record<Range, MessageKey> = {
    '1': 'points.range1',
    '7': 'points.range7',
    '30': 'points.range30',
};

/** A balance with the name that belongs to it. Points earned while the person
 *  watches Twitch themselves reach Fall with a channel ID only, and Twitch says
 *  who that is. */
interface Known extends ChannelBalanceView {
    name: string;
}

function withNames(
    channels: ChannelBalanceView[],
    faceOf: (channel: ChannelRef) => ChannelFace | undefined,
    unnamed: string,
): Known[] {
    return channels
        .map((channel) => {
            const known = faceOf({ id: channel.channel_id, login: channel.login });

            return {
                ...channel,
                login: channel.login || known?.login || '',
                name: channel.display_name || channel.login || known?.display_name || unnamed,
            };
        })
        .sort((a, b) => b.balance - a.balance);
}

/** What the account holds on each channel, and how the chosen one got there. */
export default function Balances({ channels }: { channels: ChannelBalanceView[] }) {
    const t = useT();
    const now = useNow();
    const [picked, setPicked] = useState('');
    const [open, setOpen] = useState(false);
    const faceOf = useFaces(channels.map(({ channel_id, login }) => ({ id: channel_id, login })));
    const known = withNames(channels, faceOf, t('points.unnamed'));
    const current = known.find((channel) => channel.channel_id === picked) ?? known[0];

    if (!current) {
        return <Empty title={t('points.balancesEmpty')} hint={t('points.balancesEmptyHint')} />;
    }

    return (
        <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.5fr)] gap-12">
            <div>
                <ul>
                    {known.slice(0, open ? known.length : PREVIEW).map((channel) => (
                        <li key={channel.channel_id}>
                            <button
                                type="button"
                                aria-pressed={channel === current}
                                onClick={() => setPicked(channel.channel_id)}
                                className={`-mx-3 flex w-[calc(100%+1.5rem)] items-center gap-3 rounded-lg px-3 py-2 text-left transition-colors ${
                                    channel === current ? 'bg-raised' : 'hover:bg-hover'
                                }`}
                            >
                                <ChannelPicture
                                    channel={{ id: channel.channel_id, login: channel.login }}
                                    name={channel.name}
                                />
                                <span className="min-w-0 flex-1">
                                    <span className={`block ${rowName}`}>{channel.name}</span>
                                    <span className={`block ${rowMeta}`}>{elapsed(channel.updated_at, t, now)}</span>
                                </span>
                                <span className="shrink-0 text-right" title={exactCount(channel.balance)}>
                                    <span className="block">{formatCount(channel.balance)}</span>
                                    {channel.session_gain > 0 ? (
                                        <span
                                            className="block text-meta text-success-ink"
                                            title={t('points.sessionGain')}
                                        >
                                            +{formatCount(channel.session_gain)}
                                        </span>
                                    ) : null}
                                </span>
                            </button>
                        </li>
                    ))}
                </ul>
                {known.length > PREVIEW ? (
                    <ShowMore open={open} count={known.length - PREVIEW} onToggle={() => setOpen(!open)} />
                ) : null}
            </div>

            <History key={current.channel_id} channel={current} />
        </div>
    );
}

/** One balance over the last day, week or month. */
function History({ channel }: { channel: Known }) {
    const t = useT();
    const [days, setDays] = useState<Range>('7');
    // The answer remembers its range, so a new choice waits for its own.
    const [answer, setAnswer] = useState<{ days: Range; points: BalancePoint[]; failure: string } | null>(null);

    useEffect(() => {
        let alive = true;
        api.balanceHistory(channel.channel_id, Number(days))
            .then((reply) => alive && setAnswer({ days, points: reply.points, failure: '' }))
            .catch(
                (problem: unknown) =>
                    alive &&
                    setAnswer({
                        days,
                        points: [],
                        failure: problem instanceof Error ? problem.message : t('common.readFailed'),
                    }),
            );

        return () => {
            alive = false;
        };
        // A new balance is a new point on the line.
    }, [channel.channel_id, channel.balance, days, t]);

    const current = answer?.days === days ? answer : null;

    return (
        <section aria-label={t('points.history')}>
            <div className="mb-6 flex items-start justify-between gap-6">
                <div className="min-w-0">
                    <h2 className="truncate text-lead font-semibold">
                        {channel.login === '' ? (
                            channel.name
                        ) : (
                            <a
                                href={twitchChannelURL(channel.login)}
                                target="_blank"
                                rel="noreferrer"
                                title={t('common.openChannel', { name: channel.name })}
                                className={textLink}
                            >
                                {channel.name}
                            </a>
                        )}
                    </h2>
                    <p className="text-ink-faint">
                        {channel.streak_today
                            ? t('points.streakToday')
                            : t('points.updated', { time: stamp(channel.updated_at) })}
                    </p>
                </div>
                <Segments
                    value={days}
                    onChange={setDays}
                    label={t('points.historyRange')}
                    look="line"
                    options={ranges.map((range) => ({ value: range, label: t(rangeLabels[range]) }))}
                />
            </div>
            {current === null ? (
                <SkeletonRows rows={3} />
            ) : current.failure ? (
                <Notice tone="error">{current.failure}</Notice>
            ) : current.points.length === 0 ? (
                <Empty title={t('points.historyEmpty')} />
            ) : (
                <BalanceLine points={current.points} label={t('points.history')} />
            )}
        </section>
    );
}
