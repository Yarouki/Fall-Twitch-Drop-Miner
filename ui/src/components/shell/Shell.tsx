import { AnimatePresence, LayoutGroup, motion } from 'motion/react';
import { useEffect, useState, type ReactNode } from 'react';

import Ambience from './Ambience';
import MiniPlayer from './MiniPlayer';
import Sidebar from './Sidebar';
import CommandPalette from '../CommandPalette';
import Intro from '../Intro';
import { Notice } from '../ui';
import { useT } from '../../i18n';
import { useGameColor } from '../../lib/gameColor';
import { introIsOpen } from '../../lib/intro';
import { links } from '../../lib/links';
import { useLive, usePolling } from '../../lib/live';
import { usePage } from '../../lib/router';

/** The window around every page: the bar on the left, the light of the game
 *  behind the page, and the small player on every page but the one that is the
 *  player. It stays mounted while the pages change, so the cover can travel
 *  from one to the other. */
export default function Shell({ children }: { children: ReactNode }) {
    usePolling();
    const { url } = usePage();
    const t = useT();
    const status = useLive('status');
    const silent = useLive('silent');
    const [paletteOpen, setPaletteOpen] = useState(false);
    const onNow = url === links.now;

    const light = useGameColor(status?.campaign?.game.box_art_url ?? '');

    useEffect(() => {
        const onKey = (event: KeyboardEvent) => {
            if (event.ctrlKey && event.key.toLowerCase() === 'k') {
                event.preventDefault();
                // The introduction changes what a page under it would show.
                if (!introIsOpen()) {
                    setPaletteOpen((open) => !open);
                }
            }
        };

        window.addEventListener('keydown', onKey);

        return () => window.removeEventListener('keydown', onKey);
    }, []);

    return (
        <LayoutGroup>
            <div className="relative min-h-dvh">
                <Ambience light={light} strong={onNow} />
                <Sidebar onSearch={() => setPaletteOpen(true)} />

                <main className="relative ml-56 px-10 pt-9 pb-32">
                    <motion.div
                        key={url}
                        initial={{ opacity: 0 }}
                        animate={{ opacity: 1 }}
                        transition={{ duration: 0.18 }}
                        className="mx-auto max-w-5xl"
                    >
                        {silent ? (
                            <div className="mb-6">
                                <Notice tone="warning">{t('common.silent')}</Notice>
                            </div>
                        ) : null}
                        {children}
                    </motion.div>
                </main>

                <AnimatePresence>
                    {!onNow && status && (status.campaign || status.channel || status.stopped) ? (
                        <MiniPlayer key="player" status={status} />
                    ) : null}
                </AnimatePresence>

                <Intro />
                <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} />
            </div>
        </LayoutGroup>
    );
}
