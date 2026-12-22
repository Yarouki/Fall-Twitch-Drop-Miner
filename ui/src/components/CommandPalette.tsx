import {
    Command,
    CommandEmpty,
    CommandGroup,
    CommandGroupLabel,
    CommandInput,
    CommandItem,
    CommandList,
} from '@ui-sdk/react/command';
import { Dialog, DialogBackdrop, DialogContent } from '@ui-sdk/react/dialog';
import { useState } from 'react';

import { Icon, type IconName } from './icons';
import { run as runAction } from './PlayButton';
import { GameCover } from './ui';
import { useT } from '../i18n';
import { api } from '../lib/api';
import { gamesWithDrops } from '../lib/campaigns';
import { searchCampaigns } from '../lib/dropsView';
import { links, pages } from '../lib/links';
import { useLive } from '../lib/live';
import { router, usePage } from '../lib/router';

const item =
    'flex cursor-pointer items-center gap-3 rounded-lg px-3 py-2 text-ink-soft data-highlighted:bg-track data-highlighted:text-ink';
const groupLabel = 'px-3 pt-2 pb-1 text-meta text-ink-faint';

/** One field over every page, every action and every game with drops, so the
 *  keyboard reaches anything from anywhere. */
export default function CommandPalette({ open, onClose }: { open: boolean; onClose: () => void }) {
    const t = useT();

    return (
        <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
            <DialogBackdrop />
            <DialogContent aria-label={t('command.search')} initialFocus="input">
                <Palette onClose={onClose} />
            </DialogContent>
        </Dialog>
    );
}

function Palette({ onClose }: { onClose: () => void }) {
    const t = useT();
    const { url } = usePage();
    const status = useLive('status');
    const campaigns = useLive('campaigns');
    const [query, setQuery] = useState('');

    // Only what does something now: pausing a paused miner is no command.
    const actions: { value: string; icon: IconName; label: string; run: () => Promise<unknown> }[] = [
        status?.stopped
            ? { value: 'start', icon: 'play', label: t('player.resume'), run: api.start }
            : { value: 'stop', icon: 'pause', label: t('player.pause'), run: api.stop },
        { value: 'reload', icon: 'refresh', label: t('player.reload'), run: api.refresh },
        status?.points_first
            ? {
                  value: 'drops-first',
                  icon: 'drops',
                  label: t('command.dropsFirst'),
                  run: () => api.updatePointsSettings({ points_first: false }),
              }
            : {
                  value: 'points-first',
                  icon: 'points',
                  label: t('command.pointsFirst'),
                  run: () => api.updatePointsSettings({ points_first: true }),
              },
        ...(status?.watch_mode === 'points'
            ? [{ value: 'next', icon: 'next' as const, label: t('points.nextIdle'), run: api.nextIdleChannel }]
            : []),
    ];

    const pick = (value: string) => {
        const game = value.startsWith('game:') ? value.slice(5) : null;
        if (game !== null) {
            searchCampaigns(game);
        }

        const path = game !== null ? links.drops : value.startsWith('go:') ? value.slice(3) : null;
        // The page that is open stays as it is: opening it again would lose its
        // place and its state.
        if (path !== null && path !== url) {
            void router.visit(path);
        }

        const action = actions.find((entry) => entry.value === value);
        if (action) {
            void runAction(action.run);
        }
        onClose();
    };

    return (
        <Command onAction={pick} onQueryChange={(next) => setQuery(next)} autoHighlight className="block">
            <div className="flex items-center gap-3 border-b border-line-soft px-4">
                <Icon name="search" className="size-4.5 text-ink-faint" />
                <CommandInput
                    aria-label={t('command.search')}
                    placeholder={t('command.search')}
                    className="h-13 w-full border-0 bg-transparent text-lead text-ink shadow-none! outline-none placeholder:text-ink-faint"
                />
            </div>
            <CommandList className="max-h-[min(56vh,26rem)] overflow-y-auto p-2">
                <CommandEmpty className="px-3 py-6 text-ink-faint">{t('command.empty')}</CommandEmpty>
                <CommandGroup>
                    <CommandGroupLabel className={groupLabel}>{t('command.go')}</CommandGroupLabel>
                    {pages.map((page) => (
                        <CommandItem
                            key={page.name}
                            value={`go:${links[page.name]}`}
                            label={t(page.key)}
                            className={item}
                        >
                            <Icon name={page.icon} className="size-4.5 text-ink-faint" />
                            {t(page.key)}
                        </CommandItem>
                    ))}
                </CommandGroup>
                <CommandGroup>
                    <CommandGroupLabel className={groupLabel}>{t('command.actions')}</CommandGroupLabel>
                    {actions.map((action) => (
                        <CommandItem key={action.value} value={action.value} label={action.label} className={item}>
                            <Icon name={action.icon} className="size-4.5 text-ink-faint" />
                            {action.label}
                        </CommandItem>
                    ))}
                </CommandGroup>
                {/* A hundred games would bury the pages, so they wait for a word. */}
                {query.trim() === '' ? null : (
                    <CommandGroup>
                        <CommandGroupLabel className={groupLabel}>{t('command.games')}</CommandGroupLabel>
                        {gamesWithDrops(campaigns ?? [], query).map(({ game, campaigns: names }) => (
                            <CommandItem
                                key={game.name}
                                value={`game:${game.name}`}
                                label={game.name}
                                keywords={names}
                                className={item}
                            >
                                <GameCover url={game.box_art_url} />
                                {game.name}
                            </CommandItem>
                        ))}
                    </CommandGroup>
                )}
            </CommandList>
        </Command>
    );
}
