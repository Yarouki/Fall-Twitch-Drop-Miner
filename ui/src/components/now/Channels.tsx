import { Fragment, useState } from 'react';

import { run } from '../PlayButton';
import ChannelPicture from '../ChannelPicture';
import {
    ActionButton,
    Empty,
    Equalizer,
    Section,
    ShowMore,
    SkeletonRows,
    row,
    rowMeta,
    rowName,
    textLink,
} from '../ui';
import { useT } from '../../i18n';
import { api, type ChannelView, type Status } from '../../lib/api';
import { exactCount, formatCount } from '../../lib/format';
import { isWatching } from '../../lib/status';
import { twitchChannelURL } from '../../lib/twitch';

/** The channels the list draws before it asks to be opened. */
const PREVIEW = 6;

/** The channels Fall could watch. Those of the game being mined come first,
 *  because they are the ones a switch would stay with; inside each half the
 *  order is Rust's, live and busiest first. */
export default function Channels({ status, fetching }: { status: Status; fetching: boolean }) {
    const t = useT();
    const [open, setOpen] = useState(false);
    const game = status.campaign?.game.name ?? '';
    const mine = status.channels.filter((channel) => channel.game.name === game);
    const others = status.channels.filter((channel) => channel.game.name !== game);
    const channels = [...mine, ...others];

    return (
        <Section
            title={t('channels.title')}
            hint={mine.length > 1 ? t('channels.hint') : undefined}
            aside={
                channels.length > 0 ? <span className="text-meta text-ink-faint">{t('channels.viewers')}</span> : null
            }
        >
            {channels.length === 0 && fetching ? (
                <SkeletonRows rows={4} className="pt-2" />
            ) : channels.length === 0 ? (
                <Empty title={t('channels.empty')} />
            ) : (
                <ul>
                    {channels.slice(0, open ? channels.length : PREVIEW).map((channel, index) => (
                        <Fragment key={channel.id}>
                            {/* Without the line, a busier channel of another game reads as a
                                mistake in the order. */}
                            {index > 0 && index === mine.length ? (
                                <li className="pt-4 pb-1 text-meta text-ink-faint">{t('channels.others')}</li>
                            ) : null}
                            <ChannelRow channel={channel} game={game} moving={isWatching(status)} />
                        </Fragment>
                    ))}
                </ul>
            )}
            {channels.length > PREVIEW ? (
                <ShowMore open={open} count={channels.length - PREVIEW} onToggle={() => setOpen(!open)} />
            ) : null}
        </Section>
    );
}

function ChannelRow({ channel, game, moving }: { channel: ChannelView; game: string; moving: boolean }) {
    const t = useT();

    return (
        <li className={`group h-12 ${row}`}>
            <ChannelPicture
                channel={{ id: channel.id, login: channel.login }}
                name={channel.display_name}
                live={channel.online}
            />
            <div className="min-w-0 flex-1">
                <p className="flex items-center gap-2">
                    <a
                        href={twitchChannelURL(channel.login)}
                        target="_blank"
                        rel="noreferrer"
                        title={t('common.openChannel', { name: channel.display_name })}
                        className={`${rowName} ${textLink}`}
                    >
                        {channel.display_name}
                    </a>
                    {channel.watching ? <Equalizer moving={moving} className="size-3" /> : null}
                </p>
                {channel.game.name === game ? null : (
                    <p className={rowMeta}>{channel.game.name || t('channels.unknownGame')}</p>
                )}
            </div>
            {/* The count gives way to the button, so the row says one thing at a
                time and keeps its width. */}
            <span className="grid shrink-0 justify-items-end [&>*]:[grid-area:1/1]">
                <span
                    title={exactCount(channel.viewers)}
                    className={`self-center text-ink-faint transition-opacity ${
                        channel.watching || !channel.online ? '' : 'group-focus-within:opacity-0 group-hover:opacity-0'
                    }`}
                >
                    {channel.online ? formatCount(channel.viewers) : t('channels.offline')}
                </span>
                {channel.watching || !channel.online ? null : (
                    <ActionButton
                        variant="secondary"
                        label={t('channels.watch')}
                        busyLabel={t('channels.switching')}
                        aria-label={t('channels.watchName', { name: channel.display_name })}
                        title={t('channels.watchHint')}
                        className="h-8! px-3! opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 data-pending:opacity-100"
                        onClick={() => run(() => api.watchChannel(channel.id))}
                    />
                )}
            </span>
        </li>
    );
}
