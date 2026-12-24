import { Progress, ProgressTrack } from '@ui-sdk/react/progress';
import { Tooltip, TooltipTrigger } from '@ui-sdk/react/tooltip';
import { motion } from 'motion/react';
import { useState } from 'react';

import { Icon } from './icons';
import RewardDialog, { type CampaignText } from './RewardDialog';
import { Hint, RewardPicture } from './ui';
import { useT } from '../i18n';
import type { Drop } from '../lib/api';
import { dropMarks, dropState, rewardName, type CampaignFacts, type DropState } from '../lib/dropState';
import { duration, formatCount } from '../lib/format';
import { campaignTimeline, minutesLeft, place, placeMarks, type Mark } from '../lib/timeline';

/** The room one reward needs on the full line, as a share of its width. The
 *  line is never narrower than 640 pixels, and a reward is 44 wide. */
const GAP = 0.085;
/** From this many marks on, the rewards are drawn small so they fit beside
 *  each other. */
const CROWDED = 11;

const settle = { type: 'spring', stiffness: 60, damping: 20 } as const;

/** The minutes of a campaign as a line, with every reward at the minute it is
 *  ready. The part already watched is filled in the colour of the game. The
 *  pointer names a reward, and a press shows all there is to know about it. */
export default function Timeline({
    campaign,
    minedDrop,
    moving,
    resting,
}: {
    campaign: CampaignFacts & CampaignText;
    /** The ID of the drop being earned, or "". */
    minedDrop: string;
    /** Fall is watching, so the head of the line is alive. */
    moving: boolean;
    /** Fall is paused or has a problem, so the drop is on hold. */
    resting: boolean;
}) {
    const t = useT();
    // The reward that was pressed, by the first drop its mark had then. Twitch
    // can add a drop to the same minute while the details are open.
    const [picked, setPicked] = useState('');
    const [open, setOpen] = useState(false);
    const { total, now, marks } = campaignTimeline(campaign.drops);
    const shown = marks.find((mark) => mark.drops.some((drop) => drop.id === picked));
    // The line moved on to another campaign. Its details must not open again by
    // themselves when it comes back to this one.
    if (open && !shown) {
        setOpen(false);
    }
    const minutes = marks.map((mark) => mark.at);
    const places = placeMarks(minutes, total, GAP);
    const head = place(now, minutes, places) * 100;
    const crowded = marks.length >= CROWDED;

    if (marks.length === 0) {
        return null;
    }

    return (
        <div className="pr-6">
            <div className="relative h-24">
                <Progress
                    value={(now / total) * 100}
                    aria-label={t('drop.minutesAria', { current: now, required: total })}
                    className="absolute inset-x-0 top-16"
                >
                    <ProgressTrack className="h-1.5 rounded-full bg-track">
                        <motion.div
                            className="h-full rounded-full bg-accent"
                            initial={false}
                            animate={{ width: `${head}%` }}
                            transition={settle}
                        />
                    </ProgressTrack>
                </Progress>

                {now < total ? (
                    <motion.span
                        aria-hidden
                        className="absolute top-[4.1875rem] z-10 -mt-1.5 -ml-1.5 size-3 rounded-full bg-accent"
                        initial={false}
                        animate={{ left: `${head}%` }}
                        transition={settle}
                    >
                        <span
                            className={`absolute inset-0 -z-10 rounded-full ${moving ? 'motion-safe:animate-breathe motion-safe:bg-accent' : ''}`}
                        />
                    </motion.span>
                ) : null}

                {marks.map((mark, index) => (
                    <RewardMark
                        key={mark.at}
                        mark={mark}
                        left={places[index] * 100}
                        campaign={campaign}
                        minedDrop={minedDrop}
                        resting={resting}
                        crowded={crowded}
                        labelled={!crowded || index % 2 === marks.length % 2 || index === marks.length - 1}
                        onPick={() => {
                            setPicked(mark.drops[0].id);
                            setOpen(true);
                        }}
                    />
                ))}
            </div>

            {shown ? (
                <RewardDialog
                    open={open}
                    onClose={() => setOpen(false)}
                    drops={shown.drops}
                    states={shown.drops.map((drop) => dropState(drop, campaign, { minedDrop, resting }))}
                    left={shown.drops.map((drop) => minutesLeft(drop, campaign.drops))}
                    at={shown.at}
                    campaign={campaign}
                />
            ) : null}
        </div>
    );
}

/** The state a mark shows when it holds several rewards: the one of the reward
 *  being earned, else of the first that is still open. */
function stateOfMark(drops: Drop[], states: DropState[]): DropState {
    const mined = states.findIndex((state) => state === 'mining' || state === 'resting');
    const open = drops.findIndex((drop) => !drop.claimed);

    return states[mined >= 0 ? mined : open >= 0 ? open : 0];
}

function RewardMark({
    mark,
    left,
    campaign,
    minedDrop,
    resting,
    crowded,
    labelled,
    onPick,
}: {
    mark: Mark;
    left: number;
    campaign: CampaignFacts;
    minedDrop: string;
    resting: boolean;
    crowded: boolean;
    labelled: boolean;
    onPick: () => void;
}) {
    const t = useT();
    const states = mark.drops.map((drop) => dropState(drop, campaign, { minedDrop, resting }));
    const state = stateOfMark(mark.drops, states);
    const current = state === 'mining' || state === 'resting';
    const { icon, label, look } = dropMarks[state];
    const first = mark.drops[0];
    const names = mark.drops.map(rewardName).join(', ');
    const box = crowded ? 'size-7 rounded-md' : 'size-11 rounded-lg';

    return (
        <div className="absolute inset-y-0 flex -translate-x-1/2 flex-col items-center" style={{ left: `${left}%` }}>
            <Tooltip>
                <TooltipTrigger
                    aria-label={`${names}, ${t(label)}`}
                    aria-haspopup="dialog"
                    onClick={onPick}
                    className={`relative mt-auto mb-2 grid place-items-center rounded-lg transition duration-300 ${
                        current
                            ? 'ring-2 ring-accent ring-offset-3 ring-offset-canvas'
                            : mark.claimed
                              ? ''
                              : 'opacity-55 hover:opacity-100'
                    }`}
                >
                    <RewardPicture url={first.benefits[0]?.image_url} className={box} />
                    {icon && state !== 'mining' ? (
                        <motion.span
                            // A claim lands with a small jump, so the eye finds it.
                            key={state}
                            initial={{ scale: 0.4 }}
                            animate={{ scale: 1 }}
                            transition={{ type: 'spring', stiffness: 500, damping: 18 }}
                            className={`absolute -right-1.5 -bottom-1.5 grid size-5 place-items-center rounded-full bg-raised ${look}`}
                        >
                            <Icon name={icon} className="size-3" />
                        </motion.span>
                    ) : null}
                    {mark.drops.length > 1 ? (
                        <span className="absolute -top-1.5 -right-1.5 rounded-full bg-raised px-1.5 text-meta font-medium text-ink-soft">
                            {mark.drops.length}
                        </span>
                    ) : null}
                </TooltipTrigger>
                <Hint title={names} text={`${t(label)}. ${t('timeline.at', { time: duration(mark.at, t) })}`} />
            </Tooltip>
            <span aria-hidden className={`h-1.5 w-0.5 ${mark.claimed ? 'bg-canvas/60' : 'bg-ink-faint/60'}`} />
            <span
                aria-hidden
                className={`mt-2 h-4.5 text-meta whitespace-nowrap ${current ? 'font-medium text-ink' : 'text-ink-soft'}`}
            >
                {labelled ? duration(mark.at, t) : ''}
            </span>
        </div>
    );
}

/** The same line at the size of a row: how far, and where the rewards are. */
export function TimelineStrip({ drops }: { drops: Drop[] }) {
    const t = useT();
    const { total, now, marks } = campaignTimeline(drops);

    if (marks.length === 0) {
        return null;
    }

    return (
        <Progress
            value={(now / total) * 100}
            aria-label={t('drop.minutesAria', { current: formatCount(now), required: formatCount(total) })}
        >
            <ProgressTrack className="relative h-1 rounded-full bg-track">
                <div className="h-full rounded-full bg-accent" style={{ width: `${(now / total) * 100}%` }} />
                {marks.slice(0, -1).map((mark) => (
                    <span
                        key={mark.at}
                        aria-hidden
                        className="absolute top-0 h-full w-0.5 -translate-x-1/2 bg-canvas"
                        style={{ left: `${(mark.at / total) * 100}%` }}
                    />
                ))}
            </ProgressTrack>
        </Progress>
    );
}
