import { useMemo, useState } from 'react';

import { GameLink } from '../components/GameLink';
import Page from '../components/Page';
import SortableList from '../components/SortableList';
import {
    Empty,
    GameCover,
    IconAction,
    Notice,
    SavedMark,
    SearchField,
    Section,
    Spinner,
    row,
    rowDangerLook,
    rowIconLook,
    rowMeta,
    rowName,
} from '../components/ui';
import { useT } from '../i18n';
import { pluralKey } from '../lang';
import type { GameView, Settings } from '../lib/api';
import { campaignsForGame } from '../lib/campaigns';
import { focusNextRow } from '../lib/focus';
import { useGameArt } from '../lib/gameArt';
import { useGameLists } from '../lib/gameLists';
import { gameRows, type GameRow } from '../lib/gameSearch';
import { useLive } from '../lib/live';
import { useGameSearch } from '../lib/useGameSearch';

interface Props {
    games: GameView[];
    settings: Settings;
}

/** Which games Fall earns drops for and in what order. A game reaches the order only
 *  through the search, which covers every game on Twitch and not only those
 *  with a campaign now. */
export default function Games({ games: inventory, settings }: Props) {
    const t = useT();
    const lists = useGameLists(settings);
    const { priority, exclude } = lists;
    const campaigns = useLive('campaigns');
    const artOf = useGameArt(priority);
    const [query, setQuery] = useState('');
    const { found, search } = useGameSearch(query);
    const inventoryGames = useMemo(
        () => inventory.map(({ id, name, slug, box_art_url }) => ({ id, name, slug, box_art_url })),
        [inventory],
    );
    const rows = gameRows(inventoryGames, found, query);

    /** What there is to earn for a game now, in a few words. */
    const offer = (name: string): string => {
        const running = campaignsForGame(campaigns ?? [], name).length;

        return running === 0 ? t('games.noCampaign') : t(pluralKey('games.campaigns', running), { count: running });
    };

    return (
        <Page title={t('nav.games')} aside={<SavedMark saved={lists.saved} />}>
            {lists.failure ? (
                <div className="mb-6">
                    <Notice tone="error">{lists.failure}</Notice>
                </div>
            ) : null}

            <div className="grid grid-cols-2 gap-12">
                <div className="min-w-0 space-y-12">
                    <Section title={t('games.order')} hint={t('games.orderHint')}>
                        {priority.length === 0 ? (
                            <Empty title={t('games.orderEmpty')} hint={t('games.orderEmptyHint')} />
                        ) : (
                            <SortableList items={priority} onChange={lists.reorder} label={t('games.order')}>
                                {(name, index) => (
                                    <div className="flex items-center gap-3 py-2">
                                        <span className="w-5 shrink-0 text-center text-ink-faint">{index + 1}</span>
                                        <GameCover url={artOf(name)?.box_art_url} />
                                        <div className="min-w-0 flex-1">
                                            <p className={rowName}>
                                                <GameLink name={name} slug={artOf(name)?.slug ?? ''} />
                                            </p>
                                            <p className={rowMeta}>{offer(name)}</p>
                                        </div>
                                        <IconAction
                                            icon="x"
                                            label={t('games.remove', { name })}
                                            look={rowDangerLook}
                                            iconClass="size-4"
                                            onClick={(event) => {
                                                focusNextRow(event.currentTarget);
                                                lists.toggleWanted(name);
                                            }}
                                        />
                                    </div>
                                )}
                            </SortableList>
                        )}
                    </Section>

                    {exclude.length > 0 ? (
                        <Section title={t('drop.skipped')}>
                            <ul>
                                {exclude.map((name) => (
                                    <li key={name} className={row}>
                                        <GameCover url={artOf(name)?.box_art_url} />
                                        <p className={`flex-1 text-ink-soft ${rowName}`}>
                                            <GameLink name={name} slug={artOf(name)?.slug ?? ''} />
                                        </p>
                                        <IconAction
                                            icon="x"
                                            label={t('games.include', { name })}
                                            look={rowIconLook}
                                            iconClass="size-4"
                                            onClick={(event) => {
                                                focusNextRow(event.currentTarget);
                                                lists.toggleExcluded(name);
                                            }}
                                        />
                                    </li>
                                ))}
                            </ul>
                        </Section>
                    ) : null}
                </div>

                <Section title={t('games.find')} hint={t('games.findHint')}>
                    <SearchField value={query} onChange={setQuery} label={t('games.search')} />
                    <div aria-live="polite" className="flex h-9 items-center gap-2 text-meta text-ink-faint">
                        {search.phase === 'searching' ? (
                            <>
                                <Spinner className="size-3.5" />
                                {t('games.searching')}
                            </>
                        ) : (
                            t(pluralKey('games.shown', rows.length), { count: rows.length })
                        )}
                    </div>
                    {search.phase === 'failed' ? (
                        <Notice tone="error">{t('games.searchFailed', { reason: search.reason })}</Notice>
                    ) : null}
                    {rows.length === 0 && search.phase !== 'searching' ? (
                        <Empty title={t('games.noneMatch')} />
                    ) : (
                        <ul>
                            {rows.map((entry) => (
                                <FoundGame
                                    key={entry.game.id || entry.game.name}
                                    entry={entry}
                                    offer={entry.hasCampaign ? offer(entry.game.name) : t('games.noCampaign')}
                                    rank={priority.indexOf(entry.game.name) + 1}
                                    excluded={exclude.includes(entry.game.name)}
                                    onWanted={() => lists.toggleWanted(entry.game.name)}
                                    onExcluded={() => lists.toggleExcluded(entry.game.name)}
                                />
                            ))}
                        </ul>
                    )}
                </Section>
            </div>
        </Page>
    );
}

function FoundGame({
    entry,
    offer,
    rank,
    excluded,
    onWanted,
    onExcluded,
}: {
    entry: GameRow;
    offer: string;
    /** The place in the order, or 0. */
    rank: number;
    excluded: boolean;
    onWanted: () => void;
    onExcluded: () => void;
}) {
    const t = useT();
    const { name, slug, box_art_url } = entry.game;

    return (
        <li className={`[contain-intrinsic-size:auto_3.5rem] [content-visibility:auto] ${row}`}>
            <GameCover url={box_art_url} />
            <div className="min-w-0 flex-1">
                <p className={rowName}>
                    <GameLink name={name} slug={slug} />
                </p>
                <p className={rowMeta}>
                    {rank > 0 ? t('games.place', { place: rank }) : excluded ? t('drop.skipped') : offer}
                </p>
            </div>
            <IconAction
                icon={rank > 0 ? 'check' : 'plus'}
                label={rank > 0 ? t('games.remove', { name }) : t('games.add', { name })}
                look={rank > 0 ? 'size-8 rounded-lg text-accent hover:bg-hover' : rowIconLook}
                iconClass="size-4"
                onClick={onWanted}
            />
            <IconAction
                icon="ban"
                label={excluded ? t('games.include', { name }) : t('games.exclude', { name })}
                look={excluded ? 'size-8 rounded-lg text-danger hover:bg-hover' : rowDangerLook}
                iconClass="size-4"
                onClick={onExcluded}
            />
        </li>
    );
}
