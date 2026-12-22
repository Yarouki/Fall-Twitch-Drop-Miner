import { useState } from 'react';

import ChannelPicture from '../ChannelPicture';
import WatchNow from '../points/WatchNow';
import { Empty, Section, ShowMore, row, rowMeta, rowName, textLink } from '../ui';
import { useT } from '../../i18n';
import type { IdleChannelView } from '../../lib/api';
import { useFollowed } from '../../lib/followed';
import { exactCount, formatCount } from '../../lib/format';
import { isLive } from '../../lib/idle';
import { links } from '../../lib/links';
import { Link } from '../../lib/router';
import { twitchChannelURL } from '../../lib/twitch';

/** The channels the list draws before it asks to be opened. */
const PREVIEW = 6;

/** The channels Fall collects points on, in their order. They stand on the
 *  first page while points come first, in the place of the drop channels. */
export default function YourChannels({ channels }: { channels: IdleChannelView[] }) {
    const t = useT();
    const [open, setOpen] = useState(false);
    const { followed } = useFollowed();
    const known = new Map(
        (followed.phase === 'ready' ? followed.channels : []).map((channel) => [channel.login, channel]),
    );

    return (
        <Section
            title={t('idle.title')}
            hint={channels.length > 1 ? t('idle.orderHint') : undefined}
            aside={
                <Link href={links.points} className="text-ink-faint transition-colors hover:text-ink">
                    {t('idle.change')}
                </Link>
            }
        >
            {channels.length === 0 ? (
                <Empty title={t('idle.empty')} hint={t('idle.emptyHint')} />
            ) : (
                <ul>
                    {channels.slice(0, open ? channels.length : PREVIEW).map((seen) => {
                        const { login } = seen;
                        const channel = known.get(login);
                        const name = channel?.display_name || login;
                        const live = isLive(channel, seen);
                        // Without its count a live channel is only called live.
                        const viewers = live && channel?.live ? channel.viewers : null;

                        return (
                            <li key={login} className={`h-12 ${row}`}>
                                <ChannelPicture channel={{ id: channel?.id, login }} name={name} live={live} />
                                <a
                                    href={twitchChannelURL(login)}
                                    target="_blank"
                                    rel="noreferrer"
                                    title={t('common.openChannel', { name })}
                                    className={`${rowName} ${textLink}`}
                                >
                                    {name}
                                </a>
                                <span
                                    className={`ml-auto shrink-0 ${rowMeta}`}
                                    title={viewers === null ? undefined : exactCount(viewers)}
                                >
                                    {viewers !== null
                                        ? formatCount(viewers)
                                        : t(live ? 'idle.live' : 'channels.offline')}
                                </span>
                                <WatchNow login={login} name={name} live={live} />
                            </li>
                        );
                    })}
                </ul>
            )}
            {channels.length > PREVIEW ? (
                <ShowMore open={open} count={channels.length - PREVIEW} onToggle={() => setOpen(!open)} />
            ) : null}
        </Section>
    );
}
