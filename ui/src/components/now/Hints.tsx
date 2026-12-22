import { AnimatePresence, motion } from 'motion/react';

import { Icon } from '../icons';
import { textLink } from '../ui';
import { useT } from '../../i18n';
import type { CampaignView } from '../../lib/api';
import { duration } from '../../lib/format';
import { campaignHints } from '../../lib/hints';
import { httpsLink } from '../../lib/twitch';

/** How many hints stand on the page at once. More of them read as noise. */
const SHOWN = 3;

/** What the person would miss without a word: a wanted campaign about to end,
 *  or one that cannot count because the game account is not linked. */
export default function Hints({ campaigns, mined }: { campaigns: CampaignView[]; mined: string }) {
    const t = useT();
    const hints = campaignHints(campaigns, { mined }).slice(0, SHOWN);

    return (
        <ul className="mt-6">
            <AnimatePresence initial={false}>
                {hints.map(({ kind, campaign, left }) => {
                    const link = httpsLink(campaign.link_url);

                    return (
                        <motion.li
                            key={`${kind}-${campaign.id}`}
                            initial={{ height: 0, opacity: 0 }}
                            animate={{ height: 'auto', opacity: 1 }}
                            exit={{ height: 0, opacity: 0 }}
                            transition={{ duration: 0.25 }}
                            className="overflow-hidden"
                        >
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
