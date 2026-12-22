import { motion } from 'motion/react';

import { FallLogo } from '../FallLogo';
import { Icon } from '../icons';
import { PlayButton } from '../PlayButton';
import ChannelPicture from '../ChannelPicture';
import { Equalizer, GameCover, rowMeta, rowName } from '../ui';
import { useT } from '../../i18n';
import type { Status } from '../../lib/api';
import { rewardName } from '../../lib/dropState';
import { duration } from '../../lib/format';
import { links } from '../../lib/links';
import { Link } from '../../lib/router';
import { isWatching } from '../../lib/status';

/** What is on, at the foot of every other page: a press anywhere but on the
 *  button leads back to it. */
export default function MiniPlayer({ status }: { status: Status }) {
    const t = useT();
    const { campaign, drop, channel, stopped } = status;
    const moving = isWatching(status);
    const failed = !stopped && status.state === 'error';
    const left = drop ? Math.max(0, drop.required_minutes - drop.current_minutes) : 0;
    const share = drop && drop.required_minutes > 0 ? drop.current_minutes / drop.required_minutes : 0;
    // A pause forgets the channel, and with points first no drop comes next either.
    const nothing = !campaign && !channel;
    const title = nothing
        ? t('now.pausedTitle')
        : drop
          ? rewardName(drop)
          : (campaign?.name ?? channel?.display_name ?? '');
    const place = campaign
        ? [campaign.game.name, channel?.display_name]
        : [t(nothing ? 'now.pausedHint' : 'now.forPoints')];

    return (
        <motion.div
            initial={{ y: 90 }}
            animate={{ y: 0 }}
            exit={{ y: 90 }}
            transition={{ type: 'spring', stiffness: 420, damping: 40 }}
            data-mini-player
            className="fixed right-0 bottom-0 left-56 z-20 border-t border-line-soft bg-surface"
        >
            <div aria-hidden className="h-0.5 bg-track/60">
                <motion.div
                    className={`h-full ${stopped || failed ? 'bg-ink-faint' : 'bg-accent'}`}
                    initial={false}
                    animate={{ width: `${Math.min(1, share) * 100}%` }}
                    transition={{ duration: 0.8 }}
                />
            </div>

            <div className="px-10">
                <div className="mx-auto flex max-w-5xl items-center gap-4 py-2.5">
                    <Link
                        href={links.now}
                        title={t('player.open')}
                        className="flex min-w-0 flex-1 items-center gap-4 rounded-lg"
                    >
                        <motion.span layoutId="cover" transition={{ type: 'spring', stiffness: 320, damping: 36 }}>
                            {campaign ? (
                                <GameCover url={campaign.game.box_art_url} size="bar" />
                            ) : nothing ? (
                                <FallLogo className="size-12 text-accent" />
                            ) : (
                                <ChannelPicture
                                    channel={{ id: channel?.id, login: channel?.login }}
                                    name={title}
                                    className="size-12 text-lead"
                                />
                            )}
                        </motion.span>
                        <span className="min-w-0">
                            <span className="flex items-center gap-2.5">
                                <span className={rowName}>{title}</span>
                                <Equalizer moving={moving} />
                            </span>
                            <span className={`block ${rowMeta}`}>{place.filter(Boolean).join(', ')}</span>
                        </span>
                    </Link>

                    {failed ? (
                        <span className="flex shrink-0 items-center gap-2 font-medium text-danger">
                            <Icon name="alert" />
                            {t('state.error')}
                        </span>
                    ) : nothing ? null : drop || stopped ? (
                        <span className="shrink-0 text-ink-soft">
                            {stopped ? t('state.stopped') : t('now.left', { time: duration(left, t) })}
                        </span>
                    ) : null}
                    <PlayButton stopped={stopped} size="small" />
                </div>
            </div>
        </motion.div>
    );
}
