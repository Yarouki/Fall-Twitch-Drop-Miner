import { Dialog, DialogBackdrop, DialogClose, DialogContent, DialogTitle } from '@ui-sdk/react/dialog';

import { Icon } from './icons';
import { RewardPicture, rowIconLook, textLink } from './ui';
import { useT } from '../i18n';
import type { MessageKey } from '../lang';
import type { Benefit, Drop } from '../lib/api';
import { dropMarks, type DropState } from '../lib/dropState';
import { duration } from '../lib/format';
import { httpsLink } from '../lib/twitch';

/** The words for the kinds of reward that say where they end up. */
const kinds: Record<string, MessageKey> = {
    BADGE: 'reward.badge',
    EMOTE: 'reward.emote',
};

/** What the campaign says about itself. */
export interface CampaignText {
    name: string;
    description: string;
    details_url: string;
}

/** Everything Fall knows about the rewards of one minute: a large picture, the
 *  name, how long it still takes, and what the organiser wrote. Twitch has no text for a
 *  single reward, only one for the campaign. */
export default function RewardDialog({
    open,
    onClose,
    drops,
    states,
    left,
    at,
    campaign,
}: {
    open: boolean;
    onClose: () => void;
    drops: Drop[];
    /** The state of each drop, in the same order. */
    states: DropState[];
    /** The minutes until each drop is ready, in the same order. */
    left: number[];
    /** The minute of the line all of them are ready at. */
    at: number;
    campaign: CampaignText;
}) {
    const t = useT();
    const link = httpsLink(campaign.details_url);
    const rewards = drops.flatMap((drop, index) =>
        (drop.benefits.length > 0 ? drop.benefits : [null]).map((benefit) => ({
            drop,
            benefit,
            state: states[index],
            left: left[index],
        })),
    );

    return (
        <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
            <DialogBackdrop />
            <DialogContent initialFocus="content" className="[--dialog-width:34rem]">
                {/* It stays in the corner while a long text scrolls under it. */}
                <div className="sticky top-0 z-10 h-0">
                    <DialogClose
                        aria-label={t('common.close')}
                        className={`absolute top-3 right-3 grid place-items-center bg-raised transition-colors ${rowIconLook}`}
                    >
                        <Icon name="x" />
                    </DialogClose>
                </div>

                <ul className="space-y-5 p-6 pr-14">
                    {rewards.map(({ drop, benefit, state, left: minutes }, index) => (
                        <li key={`${drop.id}-${benefit?.id ?? ''}`} className="flex items-center gap-6">
                            <RewardPicture
                                url={benefit?.image_url}
                                className={rewards.length > 1 ? 'size-24 rounded-xl' : 'size-44 rounded-2xl'}
                            />
                            <div className="min-w-0 flex-1">
                                <Name first={index === 0}>{benefit?.name || drop.name}</Name>
                                <Facts drop={drop} benefit={benefit} state={state} left={minutes} at={at} />
                            </div>
                        </li>
                    ))}
                </ul>

                {campaign.description !== '' || link ? (
                    <div className="border-t border-line px-6 py-5">
                        <h3 className="font-medium">{campaign.name}</h3>
                        {campaign.description === '' ? null : (
                            <p className="mt-1.5 text-pretty whitespace-pre-line text-ink-soft select-text [overflow-wrap:anywhere]">
                                {campaign.description}
                            </p>
                        )}
                        {link ? (
                            <a
                                href={link}
                                target="_blank"
                                rel="noreferrer"
                                className={`mt-3 inline-flex items-center gap-1.5 font-medium ${textLink}`}
                            >
                                {t('reward.more')}
                                <Icon name="externalLink" className="size-3.5" />
                            </a>
                        ) : null}
                    </div>
                ) : null}
            </DialogContent>
        </Dialog>
    );
}

/** The first name is also the name of the dialog. */
function Name({ first, children }: { first: boolean; children: string }) {
    const look = 'text-title font-semibold text-balance [overflow-wrap:anywhere]';

    return first ? <DialogTitle className={look}>{children}</DialogTitle> : <h2 className={look}>{children}</h2>;
}

function Facts({
    drop,
    benefit,
    state,
    left,
    at,
}: {
    drop: Drop;
    benefit: Benefit | null;
    state: DropState;
    left: number;
    at: number;
}) {
    const t = useT();
    const { icon, label, look } = dropMarks[state];
    const kind = kinds[benefit?.type ?? ''];

    return (
        <div className="mt-2 space-y-1 text-ink-soft">
            <p className="flex items-center gap-2">
                {icon ? <Icon name={icon} className={`size-4 ${look}`} /> : null}
                {t(label)}
            </p>
            {drop.required_minutes > 0 ? (
                <p>
                    {drop.claimed
                        ? t('timeline.at', { time: duration(at, t) })
                        : t('now.left', { time: duration(left, t) })}
                </p>
            ) : null}
            {kind ? <p>{t(kind)}</p> : null}
        </div>
    );
}
