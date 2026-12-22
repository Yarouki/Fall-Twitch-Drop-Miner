// The route table: one entry per page, keyed by its path in `lib/links.ts`. A
// loader reads what the page draws, so a page opens with its content.

import Drops from './pages/Drops';
import Games from './pages/Games';
import Help from './pages/Help';
import Logs from './pages/Logs';
import Now from './pages/Now';
import Points from './pages/Points';
import Settings from './pages/Settings';
import { api } from './lib/api';
import { links } from './lib/links';
import { primeCampaigns, primeLive } from './lib/live';
import type { Route } from './lib/router';
import { settled } from './lib/saving';

/** How many log lines the page opens with, newest last. */
const LOG_BACKLOG = 200;

/** How many bets the points page counts over: all Rust keeps. */
const BETS = 500;

export const routes: Record<string, Route> = {
    [links.now]: {
        name: 'Now',
        component: Now,
        load: async () => {
            await primeLive();

            return {};
        },
    },
    [links.drops]: {
        name: 'Drops',
        component: Drops,
        load: async () => {
            await Promise.all([primeLive(), primeCampaigns()]);

            return {};
        },
    },
    [links.games]: {
        name: 'Games',
        component: Games,
        load: async () => {
            await settled();

            return api.games();
        },
    },
    [links.points]: {
        name: 'Points',
        component: Points,
        load: async () => {
            await settled();
            const [balances, predictions, settings] = await Promise.all([
                api.balances(),
                api.predictions(BETS),
                api.pointsSettings(),
            ]);

            return { channels: balances.channels, predictions: predictions.predictions, settings };
        },
    },
    [links.logs]: {
        name: 'Logs',
        component: Logs,
        load: async () => ({ entries: (await api.logs(0, LOG_BACKLOG)).entries }),
    },
    [links.help]: { name: 'Help', component: Help, load: async () => ({}) },
    [links.settings]: { name: 'Settings', component: Settings, load: () => api.settingsPage() },
};
