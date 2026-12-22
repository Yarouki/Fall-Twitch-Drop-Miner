// Prediction figures, computed from the bet history Rust keeps (at most 500
// rows). Only a decided bet, WIN or LOSE, moves the net: a refund returns the
// stake, and an UNKNOWN or PENDING bet has no result yet.

import type { BetStrategy, PredictionRecord } from './api';

const dayMs = 24 * 60 * 60 * 1000;

/** What one bet won or lost. `points_won` is the gross payout, stake included. */
export function betNet(record: PredictionRecord): number {
    if (record.result === 'WIN' || record.result === 'LOSE') {
        return record.points_won - record.points_bet;
    }

    return 0;
}

/** wins / (wins + losses) as a whole percent, or null before a bet is decided. */
function rate(wins: number, losses: number): number | null {
    const decided = wins + losses;

    return decided === 0 ? null : Math.round((wins / decided) * 100);
}

function tally(records: PredictionRecord[]) {
    let wins = 0;
    let losses = 0;
    let net = 0;
    let staked = 0;

    for (const record of records) {
        if (record.result === 'WIN') {
            wins += 1;
        } else if (record.result === 'LOSE') {
            losses += 1;
        } else {
            continue;
        }
        net += betNet(record);
        staked += record.points_bet;
    }

    return { wins, losses, net, staked, winRate: rate(wins, losses) };
}

export interface PredictionStats {
    total: number;
    wins: number;
    losses: number;
    refunded: number;
    unknown: number;
    /** Points staked on bets whose result never arrived. */
    unknownStake: number;
    pending: number;
    winRate: number | null;
    net: number;
    /** Points staked on decided bets, the base of the return. */
    staked: number;
}

/** The summary figures over a set of bets. */
export function predictionStats(records: PredictionRecord[]): PredictionStats {
    const decided = tally(records);
    const unknown = records.filter((record) => record.result === 'UNKNOWN');

    return {
        total: records.length,
        wins: decided.wins,
        losses: decided.losses,
        refunded: records.filter((record) => record.result === 'REFUNDED').length,
        unknown: unknown.length,
        unknownStake: unknown.reduce((sum, record) => sum + record.points_bet, 0),
        pending: records.filter((record) => record.result === 'PENDING').length,
        winRate: decided.winRate,
        net: decided.net,
        staked: decided.staked,
    };
}

export interface StrategyStats {
    strategy: BetStrategy;
    bets: number;
    wins: number;
    losses: number;
    winRate: number | null;
    net: number;
    staked: number;
    /** net / staked, or null when nothing was decided. */
    roi: number | null;
}

/** The figures per strategy, in the order each strategy first appears. */
export function strategyStats(records: PredictionRecord[]): StrategyStats[] {
    const groups = new Map<BetStrategy, PredictionRecord[]>();
    for (const record of records) {
        groups.set(record.strategy, [...(groups.get(record.strategy) ?? []), record]);
    }

    return [...groups].map(([strategy, group]) => {
        const decided = tally(group);

        return {
            strategy,
            bets: group.length,
            ...decided,
            roi: decided.staked === 0 ? null : decided.net / decided.staked,
        };
    });
}

export interface ChannelStats {
    login: string;
    bets: number;
    wins: number;
    losses: number;
    winRate: number | null;
    net: number;
}

/** The figures per channel, worst net first, then by login. */
export function channelStats(records: PredictionRecord[]): ChannelStats[] {
    const groups = new Map<string, PredictionRecord[]>();
    for (const record of records) {
        groups.set(record.channel_login, [...(groups.get(record.channel_login) ?? []), record]);
    }

    return [...groups]
        .map(([login, group]) => {
            const { wins, losses, winRate, net } = tally(group);

            return { login, bets: group.length, wins, losses, winRate, net };
        })
        .sort((a, b) => a.net - b.net || a.login.localeCompare(b.login));
}

/** The bets placed within the last `days` days before `now`. */
export function withinDays(records: PredictionRecord[], days: number, now: Date = new Date()): PredictionRecord[] {
    const since = now.getTime() - days * dayMs;

    return records.filter((record) => new Date(record.placed_at).getTime() >= since);
}
