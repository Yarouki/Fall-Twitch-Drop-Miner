import { useMemo, useState } from 'react';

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
    rowMeta,
    rowName,
    textLink,
} from '../ui';
import { useT } from '../../i18n';
import type { FollowedChannel } from '../../lib/api';
import type { Followed } from '../../lib/followed';
import { focusNextRow } from '../../lib/focus';
import { formatCount } from '../../lib/format';
import { addIdleChannel, IDLE_CHANNELS_MAX, matchingFollowed } from '../../lib/idle';
import { twitchChannelURL } from '../../lib/twitch';

interface Props {
    /** Lowercase logins in priority order. */
    idle: string[];
    onChange: (idle: string[]) => void;
    followed: Followed;
    onRetry: () => void;
}

/** The channels watched for points while there is no drop to earn: the list in
 *  its order, and beside it the followed channels it is filled from, so every
 *  entry is a channel that exists. */
export default function IdleChannels({ idle, onChange, followed, onRetry }: Props) {
    const t = useT();
    const [full, setFull] = useState(false);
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
        <div className="grid grid-cols-2 gap-12">
            <Section title={t('idle.title')} hint={t('idle.hint')}>
                {idle.length === 0 ? (
                    <Empty title={t('idle.empty')} hint={t('idle.emptyHint')} />
                ) : (
                    <SortableList items={idle} onChange={onChange} label={t('idle.title')} nameOf={nameOf}>
                        {(login, index) => {
                            const channel = known.get(login);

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
                                        {channel?.live ? <LiveDot live /> : null}
                                    </span>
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
                                </div>
                            );
                        }}
                    </SortableList>
                )}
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
                            <li key={channel.id || channel.login}>
                                <button
                                    type="button"
                                    // Not `disabled`: the press that lists a channel must not
                                    // take the keyboard away from it.
                                    onClick={() => listed || onAdd(channel.login)}
                                    aria-disabled={listed}
                                    aria-label={words.filter((part) => part !== '').join(', ')}
                                    className="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left transition-colors hover:bg-hover aria-disabled:cursor-default aria-disabled:hover:bg-transparent"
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
                            </li>
                        );
                    })}
                </ul>
            )}
        </>
    );
}
