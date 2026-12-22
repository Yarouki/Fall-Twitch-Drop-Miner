import { useEffect, useState } from 'react';

import { GameLink } from '../GameLink';
import { Empty, GameCover, Notice, RewardPicture, SearchField, SkeletonRows, rowMeta } from '../ui';
import { useT } from '../../i18n';
import { pluralKey } from '../../lang';
import { api, type Claim } from '../../lib/api';
import { useNow } from '../../lib/clock';
import { collectionByGame } from '../../lib/collection';
import { elapsed, formatCount, stamp } from '../../lib/format';
import { useGameArt } from '../../lib/gameArt';

/** More rewards than anyone has: the page wants them all. */
const EVERYTHING = 2000;

/** Every reward Fall claimed, on a shelf per game. `claimed` is the count of
 *  claims, so the shelves fill while the page is open. */
export default function Collection({ claimed }: { claimed: number }) {
    const t = useT();
    const now = useNow();
    const [claims, setClaims] = useState<Claim[] | null>(null);
    const [failure, setFailure] = useState('');
    const [query, setQuery] = useState('');
    const shelves = collectionByGame(claims ?? [], query);
    const artOf = useGameArt();

    useEffect(() => {
        let current = true;
        api.claims(EVERYTHING)
            .then((answer) => {
                if (current) {
                    setClaims(answer.claims);
                    setFailure('');
                }
            })
            .catch((problem: unknown) => {
                if (current) {
                    setFailure(problem instanceof Error ? problem.message : t('common.readFailed'));
                }
            });

        return () => {
            current = false;
        };
    }, [claimed, t]);

    if (claims === null) {
        return failure ? <Notice tone="error">{failure}</Notice> : <SkeletonRows rows={5} />;
    }
    if (claims.length === 0) {
        return <Empty title={t('collection.empty')} hint={t('collection.emptyHint')} />;
    }

    return (
        <>
            <div className="mb-8 flex items-center justify-between gap-6">
                <p className="text-ink-faint">
                    {t(pluralKey('collection.total', claims.length), { count: formatCount(claims.length) })}
                </p>
                <SearchField value={query} onChange={setQuery} label={t('collection.search')} className="w-64" />
            </div>

            {shelves.length === 0 ? <Empty title={t('collection.none')} /> : null}
            <div className="space-y-10">
                {shelves.map((shelf) => (
                    <section key={shelf.game}>
                        <h2 className="mb-4 flex items-center gap-3">
                            <GameCover url={artOf(shelf.game)?.box_art_url} />
                            <span>
                                <span className="block text-lead font-semibold">
                                    <GameLink name={shelf.game} slug={shelf.slug} />
                                </span>
                                <span className="block text-meta text-ink-faint">
                                    {t(pluralKey('collection.count', shelf.claims.length), {
                                        count: formatCount(shelf.claims.length),
                                    })}
                                </span>
                            </span>
                        </h2>
                        <ul className="grid grid-cols-[repeat(auto-fill,minmax(7rem,1fr))] gap-x-4 gap-y-6">
                            {shelf.claims.map((claim) => (
                                <li key={claim.drop_id} className="min-w-0" title={stamp(claim.claimed_at)}>
                                    <RewardPicture url={claim.image_url} className="aspect-square w-full rounded-lg" />
                                    <p className="mt-2 line-clamp-2 [overflow-wrap:anywhere]">
                                        {claim.rewards || claim.drop_name}
                                    </p>
                                    <p className={rowMeta}>{elapsed(claim.claimed_at, t, now)}</p>
                                </li>
                            ))}
                        </ul>
                    </section>
                ))}
            </div>
        </>
    );
}
