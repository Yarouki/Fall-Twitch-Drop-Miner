import { Tooltip, TooltipTrigger } from '@ui-sdk/react/tooltip';
import { AnimatePresence, motion } from 'motion/react';
import type { ReactNode } from 'react';

import StreamStill from './StreamStill';
import ChannelPicture from '../ChannelPicture';
import { FallLogo } from '../FallLogo';
import { GameLink } from '../GameLink';
import { Icon, type IconName } from '../icons';
import { PlayButton, run } from '../PlayButton';
import Timeline from '../Timeline';
import { Badge, GameCover, Hint, IconAction, LiveDot, Notice, Spinner, textLink } from '../ui';
import { useT } from '../../i18n';
import { pluralKey, type MessageKey } from '../../lang';
import { api, type Channel, type PointsStatus, type Status } from '../../lib/api';
import { dropState, rewardName, type DropState } from '../../lib/dropState';
import { useNow } from '../../lib/clock';
import { clockAfter, duration, elapsed, exactCount, formatCount, stamp } from '../../lib/format';
import { awaitingFirstInventory, isWatching } from '../../lib/status';
import { twitchChannelURL } from '../../lib/twitch';

const travel = { type: 'spring', stiffness: 320, damping: 36 } as const;

interface Props {
    status: Status;
    points: PointsStatus | null;
    /** The still beside the text is folded out. */
    still: boolean;
    onStill: (open: boolean) => void;
    /** The stream plays below, so its still has nothing to add. */
    playing: boolean;
    onPlay: () => void;
}

/** What Fall does right now, as a player shows its track: the cover, what is
 *  being earned and where, the controls, and the line to the next reward. */
export default function Hero({ status, points, still, onStill, playing, onPlay }: Props) {
    const t = useT();
    const { campaign, drop, channel, stopped } = status;
    const forPoints = channel !== null && status.watch_mode === 'points';

    if (!campaign && !forPoints) {
        return <Nothing status={status} idle={(points?.idle_channels.length ?? 0) > 0} />;
    }

    return (
        <section aria-label={t('nav.now')}>
            {status.state === 'error' && status.last_error ? (
                <div className="mb-6">
                    <Notice tone="error">
                        {status.last_error} {t('now.errorHint')}
                    </Notice>
                </div>
            ) : null}

            <div className="flex gap-6 roomy:gap-8">
                <motion.div
                    layoutId="cover"
                    transition={travel}
                    className={`shrink-0 self-start shadow-cover transition-[filter] duration-700 ${campaign ? 'rounded-xl' : 'rounded-full'} ${stopped ? 'grayscale-75' : ''}`}
                >
                    {campaign ? (
                        <GameCover url={campaign.game.box_art_url} size="hero" />
                    ) : (
                        <ChannelPicture
                            channel={{ id: channel?.id, login: channel?.login }}
                            name={channel?.display_name ?? ''}
                            className="size-39 text-display roomy:size-48"
                            large
                        />
                    )}
                </motion.div>

                <AnimatePresence mode="popLayout" initial={false}>
                    <motion.div
                        key={campaign?.id ?? channel?.id}
                        initial={{ opacity: 0 }}
                        animate={{ opacity: 1 }}
                        exit={{ opacity: 0 }}
                        transition={{ duration: 0.3 }}
                        className="flex min-h-52 min-w-0 flex-1 flex-col roomy:min-h-64"
                    >
                        <h1 className="line-clamp-2 text-display font-semibold text-balance [overflow-wrap:anywhere]">
                            {campaign ? (drop ? rewardName(drop) : campaign.name) : channel?.display_name}
                        </h1>
                        {campaign ? (
                            <p className="mt-2 text-lead text-ink-soft">
                                <GameLink name={campaign.game.name} slug={campaign.game.slug} className="text-ink" />
                                {drop ? <span className="ml-2.5">{campaign.name}</span> : null}
                            </p>
                        ) : (
                            <p className="mt-2 text-lead text-ink-soft">{t('now.forPoints')}</p>
                        )}
                        {channel ? <ChannelLine channel={channel} named={campaign !== null} /> : null}
                        {channel && points ? <PointsLine points={points} /> : null}

                        <div className="mt-auto flex items-center gap-2 pt-6">
                            <PlayButton stopped={stopped} />
                            {forPoints && points?.idle_channels.some((idle) => !idle.watching) ? (
                                <IconAction
                                    icon="next"
                                    label={t('points.nextIdle')}
                                    hint={t('points.nextIdleHint')}
                                    onClick={() => run(api.nextIdleChannel)}
                                />
                            ) : null}
                            <IconAction
                                icon="refresh"
                                label={t('player.reload')}
                                hint={t('player.reloadHint')}
                                onClick={() => run(api.refresh)}
                            />
                            {channel && !playing ? (
                                <>
                                    <IconAction
                                        icon={still ? 'hide' : 'show'}
                                        label={still ? t('stream.hideStill') : t('stream.showStill')}
                                        onClick={() => onStill(!still)}
                                    />
                                    <IconAction
                                        icon="stream"
                                        label={t('stream.watch')}
                                        hint={t('stream.watchHint')}
                                        onClick={onPlay}
                                    />
                                </>
                            ) : null}
                        </div>
                    </motion.div>
                </AnimatePresence>

                <AnimatePresence initial={false}>
                    {channel && still && !playing ? (
                        <StreamStill key="still" channel={channel} onPlay={onPlay} onFold={() => onStill(false)} />
                    ) : null}
                </AnimatePresence>
            </div>

            {campaign ? <Progress status={status} /> : null}
        </section>
    );
}

/** The channel that is on, and how many watch it. While Fall only collects
 *  points, the channel is the title already. */
function ChannelLine({ channel, named }: { channel: Channel; named: boolean }) {
    const t = useT();
    const open = t('common.openChannel', { name: channel.display_name });

    return (
        <p className="mt-4 flex min-w-0 items-center gap-2.5">
            {named ? (
                <ChannelPicture
                    channel={{ id: channel.id, login: channel.login }}
                    name={channel.display_name}
                    className="size-6 text-meta"
                    live={channel.online}
                />
            ) : (
                <LiveDot live={channel.online} />
            )}
            <a
                href={twitchChannelURL(channel.login)}
                target="_blank"
                rel="noreferrer"
                title={open}
                className={`truncate font-medium ${textLink}`}
            >
                {named ? channel.display_name : t('stream.onTwitch')}
            </a>
            <span className="shrink-0 text-ink-soft" title={exactCount(channel.viewers)}>
                {t(pluralKey('now.viewers', channel.viewers), { count: formatCount(channel.viewers) })}
            </span>
        </p>
    );
}

/** One small fact with its mark. The words behind the mark are in the title. */
function Fact({ icon, title, children }: { icon: IconName; title: string; children: ReactNode }) {
    return (
        <span className="flex min-w-0 items-center gap-1.5" title={title}>
            <Icon name={icon} className="size-3.5" />
            <span className="sr-only">{title}: </span>
            {children}
        </span>
    );
}

/** A fact that is only a mark, for what is nice to know and no more: the words
 *  come with the pointer or the keyboard. */
function FactMark({ icon, title, text }: { icon: IconName; title: string; text: string }) {
    return (
        <Tooltip>
            <TooltipTrigger aria-label={`${title}: ${text}`} className="grid cursor-default place-items-center">
                <Icon name={icon} />
            </TooltipTrigger>
            <Hint title={title} text={text} />
        </Tooltip>
    );
}

/** The channel points of the channel that is on: only what there is to say. */
function PointsLine({ points }: { points: PointsStatus }) {
    const t = useT();
    const now = useNow();
    const { watching, earned_today, last_chest, open_predictions } = points;
    const prediction = open_predictions[0];

    if (!watching?.points_enabled) {
        return null;
    }

    return (
        <div className="mt-2 flex flex-wrap items-center gap-x-5 gap-y-1 text-ink-soft">
            {watching.balance === null ? null : (
                <Fact icon="points" title={t('points.balance')}>
                    <span title={exactCount(watching.balance)}>{formatCount(watching.balance)}</span>
                    {earned_today > 0 ? (
                        <span className="whitespace-nowrap text-success-ink">
                            {t('points.today', { count: formatCount(earned_today) })}
                        </span>
                    ) : null}
                </Fact>
            )}
            {last_chest ? (
                <FactMark icon="chest" title={t('points.lastChest')} text={elapsed(last_chest.at, t, now)} />
            ) : null}
            {watching.streak_today ? (
                <FactMark icon="streak" title={t('points.streak')} text={t('points.streakToday')} />
            ) : null}
            {prediction ? (
                <Fact icon="trophy" title={`${t('points.openPrediction')}: ${prediction.title}`}>
                    <span className="max-w-56 truncate">
                        {prediction.bet_at ? t('points.betAt', { time: stamp(prediction.bet_at) }) : prediction.title}
                    </span>
                </Fact>
            ) : null}
        </div>
    );
}

/** What may keep the drop being earned from being finished. */
const warnings: Partial<Record<DropState, MessageKey>> = {
    tooLate: 'drop.tooLate',
    unlinked: 'drop.unlinked',
    endsSoon: 'drop.endsSoon',
};

/** The time left, and the line of the campaign under it. */
function Progress({ status }: { status: Status }) {
    const t = useT();
    const now = useNow();
    const { campaign, drop, stopped } = status;
    if (!campaign) {
        return null;
    }

    const moving = isWatching(status);
    const left = drop ? Math.max(0, drop.required_minutes - drop.current_minutes) : 0;
    const warning = drop ? warnings[dropState(drop, campaign)] : undefined;

    return (
        <div className="mt-9">
            <div className="flex items-baseline gap-3">
                <p className="text-title font-semibold">
                    {drop ? t('now.left', { time: duration(left, t) }) : t('now.allEarned')}
                </p>
                <p className="text-ink-soft">
                    {stopped
                        ? t('now.paused')
                        : moving && drop
                          ? t('now.readyAt', { time: clockAfter(left, now) })
                          : status.detail}
                </p>
                {warning ? <Badge tone="warn">{t(warning)}</Badge> : null}
                <p className="ml-auto text-ink-soft">{t('drop.ends', { time: stamp(campaign.ends_at) })}</p>
            </div>
            <Timeline
                campaign={campaign}
                minedDrop={drop?.id ?? ''}
                moving={moving}
                resting={stopped || status.state === 'error'}
            />
        </div>
    );
}

/** What the page says when there is nothing to earn, and why. */
function words(status: Status): { title: MessageKey; hint: MessageKey | null } {
    if (status.stopped) {
        return { title: 'now.pausedTitle', hint: 'now.pausedHint' };
    }
    if (status.state === 'error') {
        return { title: 'now.errorTitle', hint: null };
    }

    if (awaitingFirstInventory(status)) {
        return { title: 'now.fetchingTitle', hint: 'now.fetchingHint' };
    }

    return status.watch_reason === 'waiting'
        ? { title: 'now.waitingTitle', hint: 'now.waitingHint' }
        : { title: 'now.emptyTitle', hint: 'now.emptyHint' };
}

function Nothing({ status, idle }: { status: Status; /** There are idle channels to watch. */ idle: boolean }) {
    const t = useT();
    const { title, hint } = words(status);

    return (
        <section aria-label={t('nav.now')} className="flex min-h-72 items-center gap-10">
            <span className="grid h-64 w-48 shrink-0 place-items-center rounded-xl bg-surface text-accent">
                {awaitingFirstInventory(status) ? <Spinner className="size-8" /> : <FallLogo className="size-24" />}
            </span>
            <div className="min-w-0">
                <h1 className="text-display font-semibold text-balance">{t(title)}</h1>
                <p className="mt-3 max-w-md text-lead text-pretty text-ink-soft">
                    {hint === null ? `${status.last_error} ${t('now.errorHint')}` : t(hint)}
                    {hint === 'now.emptyHint' && !idle ? ` ${t('now.emptyIdle')}` : null}
                </p>
                <div className="mt-6 flex items-center gap-2">
                    <PlayButton stopped={status.stopped} />
                    <IconAction
                        icon="refresh"
                        label={t('player.reload')}
                        hint={t('player.reloadHint')}
                        onClick={() => run(api.refresh)}
                    />
                </div>
            </div>
        </section>
    );
}
