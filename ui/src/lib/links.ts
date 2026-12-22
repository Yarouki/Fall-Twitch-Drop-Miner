// Where each page lives. The route table in `routes.tsx` and every link read
// this one list, so a path is written once.

import type { IconName } from '../components/icons';
import type { MessageKey } from '../lang';

/** The pages the interface can open. */
export type PageName = 'now' | 'drops' | 'games' | 'points' | 'logs' | 'help' | 'settings';

export interface Page {
    name: PageName;
    key: MessageKey;
    icon: IconName;
    /** The part of the bar it stands in: what is used daily, or the foot. */
    side: 'main' | 'foot';
}

/** The path of every page. */
export const links: Record<PageName, string> = {
    now: '/',
    drops: '/drops',
    games: '/games',
    points: '/points',
    logs: '/logs',
    help: '/help',
    settings: '/settings',
};

/** The pages in the order the bar and the command palette offer them. */
export const pages: Page[] = [
    { name: 'now', key: 'nav.now', icon: 'now', side: 'main' },
    { name: 'drops', key: 'nav.drops', icon: 'drops', side: 'main' },
    { name: 'games', key: 'nav.games', icon: 'games', side: 'main' },
    { name: 'points', key: 'nav.points', icon: 'points', side: 'main' },
    { name: 'logs', key: 'nav.logs', icon: 'logs', side: 'foot' },
    { name: 'help', key: 'nav.help', icon: 'help', side: 'foot' },
    { name: 'settings', key: 'nav.settings', icon: 'settings', side: 'foot' },
];

const repository = 'https://github.com/Yarouki/Fall-Twitch-Drop-Miner';

/** Where Fall lives on the web. Each opens in the browser. */
export const project = {
    source: repository,
    issues: `${repository}/issues/new/choose`,
    license: `${repository}/blob/main/LICENSE`,
    newest: `${repository}/releases/latest`,
};
