import { Dialog, DialogBackdrop, DialogContent, DialogTitle } from '@ui-sdk/react/dialog';
import { AnimatePresence, motion } from 'motion/react';
import { useEffect, useId, useRef, useState, type ReactNode } from 'react';

import { ToggleRow } from './controls';
import { FallLogo } from './FallLogo';
import { Icon } from './icons';
import { ActionButton, Empty, GameCover, Notice, SearchField, SkeletonRows, Spinner } from './ui';
import { useT } from '../i18n';
import { translate, type MessageKey } from '../lang';
import { api, type Settings } from '../lib/api';
import { gamesWithDrops } from '../lib/campaigns';
import { useGameLists } from '../lib/gameLists';
import { gameRows } from '../lib/gameSearch';
import { closeIntro, useIntro } from '../lib/intro';
import { refreshCampaigns, useLive } from '../lib/live';
import { happened } from '../lib/status';
import { useGameSearch } from '../lib/useGameSearch';

/** What the steps set, as Rust holds it when the introduction opens, or why it
 *  could not be read. */
type Stored = { settings: Settings; autostart: boolean; failure: '' } | { settings: null; failure: string };

const titles: MessageKey[] = ['intro.welcome', 'intro.games', 'intro.run'];

/** Three steps after the first sign-in: what Fall does, the games to earn
 *  first, and where Fall goes when the window closes. */
export default function Intro() {
    const open = useIntro();

    return (
        // A press beside the window is a slip and not a choice, so it does nothing.
        <Dialog open={open} onOpenChange={(next) => !next && closeIntro()} closeOnOutsidePress={false}>
            <DialogBackdrop />
            <DialogContent initialFocus="content" className="[--dialog-width:40rem]">
                <div className="flex h-[32rem] max-h-[calc(86vh-1.5rem)] flex-col">
                    <Opening />
                </div>
            </DialogContent>
        </Dialog>
    );
}

/** Reads what is set before the first step draws, so the steps start with it. */
function Opening() {
    const t = useT();
    const [stored, setStored] = useState<Stored | null>(null);

    useEffect(() => {
        Promise.all([api.settings(), api.autostart()])
            .then(([settings, autostart]) => setStored({ settings, autostart, failure: '' }))
            .catch((problem: unknown) =>
                setStored({
                    settings: null,
                    failure: problem instanceof Error ? problem.message : t('common.readFailed'),
                }),
            );
    }, [t]);

    return stored ? (
        <Steps stored={stored} />
    ) : (
        <DialogTitle className="px-8 pt-7 text-title font-semibold">{t(titles[0])}</DialogTitle>
    );
}

/** Holds what is picked for all steps, so going back and forth loses nothing. */
function Steps({ stored }: { stored: Stored }) {
    const t = useT();
    const [step, setStep] = useState(0);
    const lists = useGameLists(stored.settings ?? { priority: [], exclude: [] });
    const autostart = useAutostart(stored.settings !== null && stored.autostart);
    const title = useRef<HTMLHeadingElement>(null);
    const shown = useRef(step);
    const position = useId();
    const last = step === titles.length - 1;
    const failure = stored.failure || lists.failure || autostart.failure;

    // The words of the step changed, so a screen reader reads them, and the
    // focus never stays on a button that is gone.
    useEffect(() => {
        if (shown.current !== step) {
            shown.current = step;
            title.current?.focus();
        }
    }, [step]);

    const pages: ReactNode[] = [
        <Welcome key="welcome" />,
        stored.settings ? <PickGames key="games" lists={lists} /> : null,
        stored.settings ? <Run key="run" checked={autostart.on} onChange={autostart.turn} /> : null,
    ];

    return (
        <>
            <div className="flex items-baseline justify-between gap-6 px-8 pt-7">
                <DialogTitle
                    ref={title}
                    tabIndex={-1}
                    aria-describedby={position}
                    className="text-title font-semibold outline-none"
                >
                    {t(titles[step])}
                </DialogTitle>
                <span id={position} className="shrink-0 text-ink-faint">
                    {t('intro.step', { step: step + 1, steps: titles.length })}
                </span>
            </div>

            <AnimatePresence mode="popLayout" initial={false}>
                <motion.div
                    key={step}
                    initial={{ opacity: 0, x: 24 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={{ opacity: 0, x: -24 }}
                    transition={{ duration: 0.2 }}
                    className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-8 py-5"
                >
                    {pages[step]}
                </motion.div>
            </AnimatePresence>

            {failure ? (
                <div className="px-8 pb-4">
                    <Notice tone="error">{failure}</Notice>
                </div>
            ) : null}
            <div className="flex items-center gap-2 border-t border-line px-8 py-4">
                {last ? null : <ActionButton variant="quiet" label={t('intro.skip')} onClick={closeIntro} />}
                <span className="flex-1" />
                {step > 0 ? <ActionButton label={t('intro.back')} onClick={() => setStep(step - 1)} /> : null}
                <ActionButton
                    variant="primary"
                    label={last ? t('intro.done') : t('intro.next')}
                    onClick={() => (last ? closeIntro() : setStep(step + 1))}
                />
            </div>
        </>
    );
}

function Welcome() {
    const t = useT();

    return (
        <div className="flex h-full items-center gap-10">
            <motion.span
                className="origin-top text-accent"
                animate={{ rotate: [-4, 5, -4] }}
                transition={{ duration: 7, repeat: Infinity, ease: 'easeInOut' }}
            >
                <FallLogo className="size-40" />
            </motion.span>
            <div className="space-y-3 text-lead text-pretty text-ink-soft">
                <p>{t('intro.what')}</p>
                <p>{t('intro.how')}</p>
                <p>{t('intro.link')}</p>
            </div>
        </div>
    );
}

/** The games with drops as covers. A press puts one on the order, in the order
 *  they were pressed. The search covers every game on Twitch. */
function PickGames({ lists: { priority, toggleWanted } }: { lists: ReturnType<typeof useGameLists> }) {
    const t = useT();
    const status = useLive('status');
    const campaigns = useLive('campaigns');
    const [query, setQuery] = useState('');
    const { found, search } = useGameSearch(query);
    const rows = gameRows(
        gamesWithDrops(campaigns ?? []).map(({ game }) => game),
        found,
        query,
    );
    // Right after the first sign-in Fall is still asking Twitch for the campaigns.
    const known = campaigns !== null && (status === null || happened(status.last_refresh));

    useEffect(() => {
        if (known) {
            void refreshCampaigns();
        }
    }, [known]);

    return (
        <>
            <p className="mb-4 text-pretty text-ink-soft">{t('intro.gamesHint')}</p>
            <SearchField value={query} onChange={setQuery} label={t('games.search')} className="mb-4" />
            {search.phase === 'failed' ? (
                <Notice tone="error">{t('games.searchFailed', { reason: search.reason })}</Notice>
            ) : null}
            {rows.length === 0 ? (
                search.phase === 'searching' ? (
                    <Spinner className="mx-auto mt-6 size-5 text-ink-faint" />
                ) : search.phase === 'failed' ? null : query.trim() !== '' ? (
                    <Empty title={t('games.noneMatch')} />
                ) : known ? (
                    <Empty title={t('intro.noGames')} hint={t('intro.noGamesHint')} />
                ) : status?.last_error ? (
                    <Notice tone="error">{status.last_error}</Notice>
                ) : (
                    <SkeletonRows rows={3} />
                )
            ) : (
                <ul className="grid grid-cols-[repeat(auto-fill,minmax(6.5rem,1fr))] gap-3">
                    {rows.map(({ game }) => {
                        const place = priority.indexOf(game.name) + 1;

                        return (
                            <li key={game.id || game.name}>
                                <button
                                    type="button"
                                    aria-pressed={place > 0}
                                    title={game.name}
                                    onClick={() => toggleWanted(game.name)}
                                    className={`relative block w-full rounded-lg p-1.5 text-left transition-colors ${place > 0 ? 'bg-track' : 'hover:bg-hover'}`}
                                >
                                    <GameCover url={game.box_art_url} size="tile" />
                                    <span className="mt-1.5 block truncate text-meta">{game.name}</span>
                                    {place > 0 ? <span className="sr-only">{t('intro.place', { place })}</span> : null}
                                    {place > 0 ? (
                                        <span
                                            aria-hidden
                                            className="absolute top-3 right-3 grid size-6 place-items-center rounded-full bg-accent text-meta font-semibold text-on-accent"
                                        >
                                            {place}
                                        </span>
                                    ) : null}
                                </button>
                            </li>
                        );
                    })}
                </ul>
            )}
        </>
    );
}

/** Whether Windows starts Fall. The registry is the only record of it, so the
 *  switch draws its answer and not the press. */
function useAutostart(initial: boolean) {
    const [on, setOn] = useState(initial);
    const [failure, setFailure] = useState('');

    const turn = async (next: boolean) => {
        setOn(next);
        setFailure('');
        try {
            setOn(await api.setAutostart(next));
        } catch (problem) {
            setOn(!next);
            setFailure(problem instanceof Error ? problem.message : translate('common.saveFailed'));
        }
    };

    return { on, failure, turn: (next: boolean) => void turn(next) };
}

function Run({ checked, onChange }: { checked: boolean; onChange: (next: boolean) => void }) {
    const t = useT();

    return (
        <div>
            <p className="mb-5 text-pretty text-ink-soft">{t('intro.runHint')}</p>
            <ToggleRow
                checked={checked}
                onChange={onChange}
                label={t('settings.autostart')}
                hint={t('settings.autostartHint')}
            />
            <div className="flex items-start gap-4 border-t border-line-soft py-4">
                <Icon name="tray" className="mt-0.5 size-5 text-accent" />
                <div>
                    <p className="font-medium">{t('intro.tray')}</p>
                    <p className="mt-0.5 text-pretty text-ink-faint">{t('intro.trayHint')}</p>
                </div>
            </div>
            <div className="flex items-start gap-4 border-t border-line-soft py-4">
                <Icon name="help" className="mt-0.5 size-5 text-accent" />
                <div>
                    <p className="font-medium">{t('intro.help')}</p>
                    <p className="mt-0.5 text-pretty text-ink-faint">{t('intro.helpHint')}</p>
                </div>
            </div>
        </div>
    );
}
