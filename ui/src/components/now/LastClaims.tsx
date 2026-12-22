import { AnimatePresence, motion } from 'motion/react';

import { RewardPicture, Section, rowMeta } from '../ui';
import { useT } from '../../i18n';
import type { Claim, Status } from '../../lib/api';
import { useNow } from '../../lib/clock';
import { elapsed, formatCount, stamp } from '../../lib/format';
import { links } from '../../lib/links';
import { Link } from '../../lib/router';

/** The rewards one row holds. */
const SHOWN = 7;

/** The last rewards as pictures, newest first. The whole collection has its
 *  own page. */
export default function LastClaims({ status, claims }: { status: Status; claims: Claim[] }) {
    const t = useT();
    const now = useNow();

    if (claims.length === 0) {
        return null;
    }

    return (
        <Section
            title={t('claims.title')}
            aside={
                <Link href={`${links.drops}`} className="text-ink-faint transition-colors hover:text-ink">
                    {t('claims.counts', {
                        today: formatCount(status.claimed_today),
                        total: formatCount(status.claimed_total),
                    })}
                </Link>
            }
        >
            <ul className="grid grid-cols-7 gap-4">
                <AnimatePresence initial={false} mode="popLayout">
                    {claims.slice(0, SHOWN).map((claim) => (
                        <motion.li
                            key={claim.drop_id}
                            layout
                            initial={{ opacity: 0, scale: 0.8 }}
                            animate={{ opacity: 1, scale: 1 }}
                            exit={{ opacity: 0 }}
                            transition={{ type: 'spring', stiffness: 380, damping: 34 }}
                            title={`${claim.rewards || claim.drop_name}, ${claim.game}, ${stamp(claim.claimed_at)}`}
                            className="min-w-0"
                        >
                            <RewardPicture url={claim.image_url} className="aspect-square w-full rounded-lg" />
                            <p className="mt-2 truncate">{claim.rewards || claim.drop_name}</p>
                            <p className={rowMeta}>{elapsed(claim.claimed_at, t, now)}</p>
                        </motion.li>
                    ))}
                </AnimatePresence>
            </ul>
        </Section>
    );
}
