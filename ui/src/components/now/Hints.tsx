import { AnimatePresence, motion } from 'motion/react';

import { Icon } from '../icons';
import { textLink } from '../ui';
import { useT } from '../../i18n';
import type { CampaignView, DropAtRisk } from '../../lib/api';
import { rewardName } from '../../lib/dropState';
import { duration, stamp } from '../../lib/format';
import { campaignHints } from '../../lib/hints';
import { httpsLink } from '../../lib/twitch';

/** How many hints stand on the page at once. More of them read as noise. */
const SHOWN = 3;

/** How a hint comes and goes. */
const folding = {
    initial: { height: 0, opacity: 0 },
    animate: { height: 'auto', opacity: 1 },
    exit: { height: 0, opacity: 0 },
    transition: { duration: 0.25 },
    className: 'overflow-hidden',
};

/** What the person would miss without a word: a drop that points would cost, a
 *  wanted campaign about to end, or one that cannot count because the game
 *  account is not linked. */
export default function Hints({
    campaigns,
    mined,
    risk,
}: {
    campaigns: CampaignView[];
    mined: string;
    risk: DropAtRisk | null;
}) {
    const t = useT();
    // The campaign of the drop at risk says it once.
    const hints = campaignHints(campaigns, { mined: risk?.drop.campaign_id ?? mined }).slice(0, SHOWN);

    return (
        <ul className="mt-6">
            <AnimatePresence initial={false}>
                {risk ? (
                    <motion.li key={`risk-${risk.drop.id}`} {...folding}>
                        <p className="flex items-center gap-3 py-1.5 text-ink">
                            <Icon name="endsSoon" className="size-4 text-warn" />
                            <span className="min-w-0 flex-1 text-pretty">
                                {t('hint.atRisk', {
                                    name: rewardName(risk.drop),
                                    game: risk.drop.game,
                                    time: stamp(risk.switch_by),
                                })}
                            </span>
                        </p>
                    </motion.li>
                ) : null}
                {hints.map(({ kind, campaign, left }) => {
                    const link = httpsLink(campaign.link_url);

                    return (
                        <motion.li key={`${kind}-${campaign.id}`} {...folding}>
                            <p className="flex items-center gap-3 py-1.5 text-ink-soft">
                                <Icon
                                    name={kind === 'endsSoon' ? 'endsSoon' : 'unlinked'}
                                    className="size-4 text-warn"
                                />
                                <span className="min-w-0 flex-1 text-pretty">
                                    {kind === 'endsSoon'
                                        ? t('hint.endsSoon', {
                                              name: campaign.name,
                                              game: campaign.game.name,
                                              time: duration(left, t),
                                              need: duration(campaign.remaining_minutes, t),
                                          })
                                        : t('hint.unlinked', { game: campaign.game.name })}
                                </span>
                                {kind === 'unlinked' && link ? (
                                    <a
                                        href={link}
                                        target="_blank"
                                        rel="noreferrer"
                                        className={`shrink-0 font-medium text-ink ${textLink}`}
                                    >
                                        {t('drop.link')}
                                    </a>
                                ) : null}
                            </p>
                        </motion.li>
                    );
                })}
            </AnimatePresence>
        </ul>
    );
}
