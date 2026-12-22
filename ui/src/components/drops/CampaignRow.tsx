import { AnimatePresence, motion } from 'motion/react';
import { useState } from 'react';

import { GameLink } from '../GameLink';
import { Icon } from '../icons';
import { TimelineStrip } from '../Timeline';
import { GameCover, RewardPicture, rowMeta, rowName } from '../ui';
import { useT } from '../../i18n';
import type { CampaignView, Drop } from '../../lib/api';
import { campaignState, dropMarks, dropState, rewardName, type DropState } from '../../lib/dropState';
import { duration, stamp } from '../../lib/format';
import { httpsLink } from '../../lib/twitch';

/** What Fall does and may do, as far as it decides how a campaign looks. */
export interface MinerFacts {
    /** The ID of the drop being earned, or "". */
    minedDrop: string;
    /** Fall is paused or has a problem. */
    resting: boolean;
    /** Campaigns for a badge or an emote count too. */
    badges: boolean;
}

/** One campaign as a row: the game, how far the drops are, and until when. A
 *  press opens the drops under it. */
export default function CampaignRow({ campaign, ...miner }: { campaign: CampaignView } & MinerFacts) {
    const t = useT();
    const [open, setOpen] = useState(false);
    const { icon, label, look } = dropMarks[campaignState(campaign, miner)];
    // An open campaign needs no word: the bar says the rest.
    const mark = icon ? (
        <>
            <Icon name={icon} className="size-3.5 roomy:size-4" />
            <span className="truncate text-ink-soft">{t(label)}</span>
        </>
    ) : null;

    return (
        <li className="border-t border-line-soft [contain-intrinsic-size:auto_5rem] [content-visibility:auto]">
            <div className="group relative flex items-center gap-4 py-3">
                <GameCover url={campaign.game.box_art_url} size="card" />
                <div className="min-w-0 flex-1">
                    <p className={rowName}>
                        {/* The button covers the row, so any place opens it, and the
                            link to the game stays a target of its own above it. */}
                        <button
                            type="button"
                            aria-expanded={open}
                            onClick={() => setOpen(!open)}
                            className="max-w-full truncate text-left after:absolute after:inset-0"
                        >
                            {campaign.name}
                        </button>
                    </p>
                    <p className={rowMeta}>
                        <GameLink name={campaign.game.name} slug={campaign.game.slug} className="relative z-10" />
                    </p>
                    {/* A narrow window has no column for the state, so it stands here. */}
                    {mark ? <p className={`flex items-center gap-1.5 text-meta roomy:hidden ${look}`}>{mark}</p> : null}
                </div>

                <span className={`hidden w-44 shrink-0 items-center gap-2 roomy:flex ${look}`}>{mark}</span>

                <div className="w-40 shrink-0 roomy:w-48">
                    <TimelineStrip drops={campaign.drops} />
                    <p className="mt-2 flex justify-between text-meta text-ink-faint">
                        <span>
                            {t('drops.count', { claimed: campaign.claimed_drops, total: campaign.total_drops })}
                        </span>
                        {campaign.remaining_minutes > 0 ? (
                            <span>{t('drops.toNext', { time: duration(campaign.remaining_minutes, t) })}</span>
                        ) : null}
                    </p>
                </div>

                <p className="w-28 shrink-0 text-right text-meta text-ink-faint">
                    {campaign.upcoming
                        ? t('drop.starts', { time: stamp(campaign.starts_at) })
                        : t('drop.ends', { time: stamp(campaign.ends_at) })}
                </p>
                <Icon
                    name="chevronDown"
                    className={`size-4 text-ink-faint transition-transform duration-200 group-hover:text-ink ${open ? 'rotate-180' : ''}`}
                />
            </div>

            <AnimatePresence initial={false}>
                {open ? (
                    <motion.div
                        key="drops"
                        initial={{ height: 0, opacity: 0 }}
                        animate={{ height: 'auto', opacity: 1 }}
                        exit={{ height: 0, opacity: 0 }}
                        transition={{ type: 'spring', stiffness: 420, damping: 42 }}
                        className="overflow-hidden"
                    >
                        <Details campaign={campaign} {...miner} />
                    </motion.div>
                ) : null}
            </AnimatePresence>
        </li>
    );
}

function Details({ campaign, badges, ...miner }: { campaign: CampaignView } & MinerFacts) {
    const t = useT();
    const link = httpsLink(campaign.link_url);
    const needsLink = !campaign.linked && !campaign.has_badge_or_emote;

    return (
        <div className="space-y-4 pb-6 pl-16">
            {needsLink ? (
                <p className="text-warn-ink">
                    {t('drops.notLinked')}{' '}
                    {link ? (
                        <a
                            href={link}
                            target="_blank"
                            rel="noreferrer"
                            className="font-medium underline underline-offset-3"
                        >
                            {t('drop.link')}
                        </a>
                    ) : null}
                </p>
            ) : null}
            {campaign.has_badge_or_emote && !badges ? <p className="text-ink-faint">{t('drops.badge')}</p> : null}
            {campaign.excluded ? <p className="text-ink-faint">{t('drops.excluded')}</p> : null}

            <ul className="grid grid-cols-2 gap-x-10 gap-y-3">
                {campaign.drops.map((drop) => (
                    <DropLine key={drop.id} drop={drop} state={dropState(drop, campaign, miner)} />
                ))}
            </ul>

            {campaign.allowed_channels.length > 0 ? (
                <p className="line-clamp-2 text-ink-faint">
                    {t('drops.onlyOn', { channels: campaign.allowed_channels.join(', ') })}
                </p>
            ) : null}
        </div>
    );
}

/** One drop: what it gives, how far it is, and the mark for its state. */
function DropLine({ drop, state }: { drop: Drop; state: DropState }) {
    const t = useT();
    const { icon, label, look } = dropMarks[state];

    return (
        <li className="flex min-w-0 items-center gap-3">
            <RewardPicture url={drop.benefits[0]?.image_url} />
            <div className="min-w-0 flex-1">
                <p className="truncate" title={rewardName(drop)}>
                    {rewardName(drop)}
                </p>
                <p className="flex items-center gap-1.5 text-meta text-ink-faint">
                    {icon ? <Icon name={icon} className={`size-3.5 ${look}`} /> : null}
                    {state === 'open' ? null : <span className="mr-1.5">{t(label)}</span>}
                    {drop.required_minutes > 0 && !drop.claimed ? (
                        <span>
                            {t('drop.minutes', {
                                current: duration(Math.min(drop.current_minutes, drop.required_minutes), t),
                                required: duration(drop.required_minutes, t),
                            })}
                        </span>
                    ) : null}
                </p>
            </div>
        </li>
    );
}
