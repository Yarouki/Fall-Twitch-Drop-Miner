// The words for the codes the points commands send: bet results and
// strategies.

import type { MessageKey } from '../lang';
import type { BetResult, BetStrategy } from './api';

const resultKeys: Record<BetResult, MessageKey> = {
    PENDING: 'bets.resultPending',
    WIN: 'bets.resultWin',
    LOSE: 'bets.resultLose',
    REFUNDED: 'bets.resultRefunded',
    UNKNOWN: 'bets.resultUnknown',
};

/** betResultKey names a bet's result. */
export function betResultKey(result: BetResult): MessageKey {
    return resultKeys[result] ?? 'bets.resultUnknown';
}

/** The strategies in the order the settings offer them, each with its name and
 *  the one line that says what it does. */
export const strategies: { value: BetStrategy; label: MessageKey; hint: MessageKey }[] = [
    { value: 'SMART', label: 'bets.smart', hint: 'bets.smartHint' },
    { value: 'VALUE', label: 'bets.value', hint: 'bets.valueHint' },
    { value: 'PERCENTAGE', label: 'bets.points', hint: 'bets.pointsHint' },
    { value: 'MOST_VOTED', label: 'bets.votes', hint: 'bets.votesHint' },
    { value: 'HIGH_ODDS', label: 'bets.longShot', hint: 'bets.longShotHint' },
];

/** strategyKey names a strategy. */
export function strategyKey(strategy: BetStrategy): MessageKey {
    return strategies.find((entry) => entry.value === strategy)?.label ?? 'bets.smart';
}
