import { useMemo, useState } from 'react';

import WatchNow from './WatchNow';
import ChannelPicture from '../ChannelPicture';
import { Icon } from '../icons';
import SortableList from '../SortableList';
import {
    ActionButton,
    ChannelAvatar,
    Empty,
    IconAction,
    LiveDot,
    Notice,
    SearchField,
    Section,
    SkeletonRows,
    rowDangerLook,
    rowIconLook,
    rowMeta,
    rowName,
    textLink,
} from '../ui';
import { useT } from '../../i18n';
import type { FollowedChannel } from '../../lib/api';
import type { Followed } from '../../lib/followed';
import { focusNextRow } from '../../lib/focus';
import { formatCount } from '../../lib/format';
import { addIdleChannel, IDLE_CHANNELS_MAX, isLive, matchingFollowed } from '../../lib/idle';
import { useLive } from '../../lib/live';
import { twitchChannelURL } from '../../lib/twitch';

interface Props {
    /** Lowercase logins in priority order. */
    idle: string[];
    onChange: (idle: string[]) => void;
    /** The logins of the list that come before drops. */
    marked: string[];
    onMark: (marked: string[]) => void;
    followed: Followed;
    onRetry: () => void;
}

/** The channels watched for points: the list in its order, and beside it the
 *  followed channels it is filled from, so every entry is a channel that
 *  exists. Each live one can be started from either side. */
export default function IdleChannels({ idle, onChange, marked, onMark, followed, onRetry }: Props) {
    const t = useT();
    const [full, setFull] = useState(false);
    const seen = useLive('points')?.idle_channels;
    const known = useMemo(
        () => new Map((followed.phase === 'ready' ? followed.channels : []).map((channel) => [channel.login, channel])),
        [followed],
    );
    const nameOf = (login: string) => known.get(login)?.display_name || login;

    const add = (login: string) => {
        const result = addIdleChannel(idle, login);
        setFull('error' in result);
        if ('list' in result) {
            onChange(result.list);
        }
    };

    const remove = (login: string) => {
        setFull(false);
        onChange(idle.filter((item) => item !== login));
    };

    return (
        <div className="grid grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)] gap-8 roomy:grid-cols-2 roomy:gap-12">
            <Section title={t('idle.title')} hint={t('idle.hint')}>
                {idle.length === 0 ? (
                    <Empty title={t('idle.empty')} hint={t('idle.emptyHint')} />
                ) : (
                    <SortableList items={idle} onChange={onChange} label={t('idle.title')} nameOf={nameOf}>
                        {(login, index) => {
                            const channel = known.get(login);
                            const starred = marked.includes(login);
                            const live = isLive(
                                channel,
                                seen?.find((entry) => entry.login === login),
                            );

                            return (
                                <div className="flex items-center gap-3 py-2">
                                    <span className="w-4 shrink-0 text-center text-ink-faint">{index + 1}</span>
                                    <ChannelPicture channel={{ id: channel?.id, login }} name={nameOf(login)} />
                                    <span className="flex min-w-0 flex-1 items-center gap-2">
                                        <a
                                            href={twitchChannelURL(login)}
                                            target="_blank"
                                            rel="noreferrer"
                                            title={t('common.openChannel', { name: nameOf(login) })}
                                            className={`${rowName} ${textLink}`}
                                        >
                                            {nameOf(login)}
                                        </a>
                                        {live ? <LiveDot live /> : null}
                                    </span>
                                    <span className="flex shrink-0">
                                        <WatchNow login={login} name={nameOf(login)} live={live} />
                                        <IconAction
                                            icon="beforeDrops"
                                            label={t('idle.star', { name: nameOf(login) })}
                                            hint={t(starred ? 'idle.starOn' : 'idle.starOff')}
                                            aria-pressed={starred}
                                            look={
                                                starred ? 'size-8 rounded-lg text-accent hover:bg-hover' : rowIconLook
                                            }
                                            iconClass={`size-4 ${starred ? 'fill-current' : ''}`}
                                            onClick={() =>
                                                onMark(
                                                    starred
                                                        ? marked.filter((item) => item !== login)
                                                        : [...marked, login],
                                                )
                                            }
                                        />
                                        <IconAction
                                            icon="x"
                                            label={t('idle.remove', { name: nameOf(login) })}
                                            look={rowDangerLook}
                                            iconClass="size-4"
                                            onClick={(event) => {
                                                focusNextRow(event.currentTarget);
                                                remove(login);
                                            }}
                                        />
                                    </span>
                                </div>
                            );
                        }}
                    </SortableList>
                )}
                {idle.length > 0 ? (
                    <p className="mt-3 flex items-start gap-2 text-pretty text-ink-faint">
                        <Icon name="beforeDrops" className="mt-0.5 size-4" />
                        {t('idle.starLine')}
                    </p>
                ) : null}
                {full ? (
                    <div className="mt-3">
                        <Notice tone="warning">{t('idle.full', { count: IDLE_CHANNELS_MAX })}</Notice>
                    </div>
                ) : null}
            </Section>

            <Section title={t('idle.pick')}>
                {followed.phase === 'loading' ? <SkeletonRows rows={5} className="pt-2" /> : null}
                {followed.phase === 'failed' ? (
                    <div className="space-y-3">
                        <Notice tone="error">{t('idle.failed', { reason: followed.reason })}</Notice>
                        <ActionButton icon="refresh" label={t('common.tryAgain')} onClick={onRetry} />
                    </div>
                ) : null}
                {followed.phase === 'ready' ? <Picker channels={followed.channels} idle={idle} onAdd={add} /> : null}
            </Section>
        </div>
    );
}

/** The followed channels with a search above them. A channel that is on the
 *  list already stays in view with a tick, so the picker reads the same before
 *  and after a press. */
function Picker({
    channels,
    idle,
    onAdd,
}: {
    channels: FollowedChannel[];
    idle: string[];
    onAdd: (login: string) => void;
}) {
    const t = useT();
    const [query, setQuery] = useState('');
    const visible = matchingFollowed(channels, query);

    if (channels.length === 0) {
        return <Empty title={t('idle.followsNone')} />;
    }

    return (
        <>
            <SearchField value={query} onChange={setQuery} label={t('idle.search')} className="mb-3" />
            {visible.length === 0 ? (
                <Empty title={t('idle.noneMatch')} />
            ) : (
                <ul className="-mx-3 max-h-[52vh] overflow-y-auto overscroll-contain">
                    {visible.map((channel) => {
                        const listed = idle.includes(channel.login);
                        const words = [
                            listed ? channel.display_name : t('idle.add', { name: channel.display_name }),
                            channel.live ? t('idle.live') : '',
                            listed ? t('idle.listed') : '',
                        ];

                        return (
                            <li
                                key={channel.id || channel.login}
                                className="flex items-center rounded-lg pr-2 transition-colors hover:bg-hover"
                            >
                                <button
                                    type="button"
                                    // Not `disabled`: the press that lists a channel must not
                                    // take the keyboard away from it.
                                    onClick={() => listed || onAdd(channel.login)}
                                    aria-disabled={listed}
                                    aria-label={words.filter((part) => part !== '').join(', ')}
                                    className="flex min-w-0 flex-1 items-center gap-3 rounded-lg px-3 py-2 text-left aria-disabled:cursor-default"
                                >
                                    <ChannelAvatar url={channel.profile_image_url} name={channel.display_name} />
                                    <span className={`min-w-0 flex-1 ${rowName}`}>{channel.display_name}</span>
                                    {channel.live ? (
                                        <span className={`flex items-center gap-2 ${rowMeta}`}>
                                            <LiveDot live />
                                            {formatCount(channel.viewers)}
                                        </span>
                                    ) : null}
                                    <Icon
                                        name={listed ? 'check' : 'plus'}
                                        className={`size-4 ${listed ? 'text-success' : 'text-ink-faint'}`}
                                    />
                                </button>
                                <WatchNow login={channel.login} name={channel.display_name} live={channel.live} />
                            </li>
                        );
                    })}
                </ul>
            )}
        </>
    );
}
