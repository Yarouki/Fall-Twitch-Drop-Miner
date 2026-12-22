import { useMemo, useState, type ReactNode } from 'react';

import ChannelPicture from '../ChannelPicture';
import { SettingRow, Segments, Stepper, ToggleRow } from '../controls';
import { Badge, Empty, IconAction, Section } from '../ui';
import { useT } from '../../i18n';
import { pluralKey } from '../../lang';
import type { PointsSettings, PredictionRecord } from '../../lib/api';
import { exactCount, formatCount, percentUnit, secondsUnit, signed, stamp } from '../../lib/format';
import type { ApplyPoints } from '../../lib/pointsSettings';
import { betResultKey, strategies, strategyKey } from '../../lib/pointsText';
import { betNet, channelStats, predictionStats, strategyStats, withinDays } from '../../lib/predictions';

/** The window "Last 30 days" counts bets over. */
const RECENT_DAYS = 30;
/** Rows of the bet table per page. */
const PER_PAGE = 15;
/** Channels the comparison draws. */
const CHANNELS = 8;

/** Bounds Rust enforces for the betting numbers (fall-model settings.rs). */
const PERCENTAGE = { min: 1, max: 100, unit: percentUnit };
const MAX_POINTS = { min: 10, max: 1_000_000, step: 10 };
const MINIMUM_POINTS = { min: 0, max: 10_000_000, step: 100 };
const GAP = { min: 0, max: 100, unit: percentUnit };
const DELAY_SECONDS = { min: 5, max: 120, unit: secondsUnit };

/** The text colour of a gain or a loss. */
function tone(value: number): string {
    return value > 0 ? 'text-success-ink' : value < 0 ? 'text-danger-ink' : 'text-ink';
}

/** Betting on predictions: whether and how, and every bet so far. */
export default function Bets({
    records,
    settings,
    onApply,
}: {
    records: PredictionRecord[];
    settings: PointsSettings;
    onApply: ApplyPoints;
}) {
    return (
        <div className="space-y-12">
            <Rules settings={settings} onApply={onApply} />
            <Results records={records} betting={settings.make_predictions} />
        </div>
    );
}

function Rules({ settings, onApply }: { settings: PointsSettings; onApply: ApplyPoints }) {
    const t = useT();
    const strategy = strategies.find((entry) => entry.value === settings.bet_strategy) ?? strategies[0];
    const typed = (patch: Partial<PointsSettings>) => onApply(patch, { typing: true });

    return (
        <div>
            <ToggleRow
                checked={settings.make_predictions}
                onChange={(value) => onApply({ make_predictions: value })}
                label={t('bets.on')}
                hint={t('bets.onHint')}
            />
            {settings.make_predictions ? (
                <>
                    <SettingRow label={t('bets.strategy')} hint={t(strategy.hint)}>
                        <Segments
                            value={settings.bet_strategy}
                            onChange={(value) => onApply({ bet_strategy: value })}
                            label={t('bets.strategy')}
                            options={strategies.map((entry) => ({ value: entry.value, label: t(entry.label) }))}
                        />
                    </SettingRow>
                    {settings.bet_strategy === 'SMART' ? (
                        <SettingRow label={t('bets.gap')} hint={t('bets.gapHint')}>
                            <Stepper
                                {...GAP}
                                label={t('bets.gap')}
                                value={settings.bet_percentage_gap}
                                onChange={(value) => typed({ bet_percentage_gap: value })}
                            />
                        </SettingRow>
                    ) : null}
                    {settings.bet_strategy === 'VALUE' ? null : (
                        <SettingRow label={t('bets.size')} hint={t('bets.sizeHint')}>
                            <Stepper
                                {...PERCENTAGE}
                                label={t('bets.size')}
                                value={settings.bet_percentage}
                                onChange={(value) => typed({ bet_percentage: value })}
                            />
                        </SettingRow>
                    )}
                    <SettingRow label={t('bets.max')}>
                        <Stepper
                            {...MAX_POINTS}
                            label={t('bets.max')}
                            value={settings.bet_max_points}
                            onChange={(value) => typed({ bet_max_points: value })}
                        />
                    </SettingRow>
                    <SettingRow label={t('bets.minimum')} hint={t('bets.minimumHint')}>
                        <Stepper
                            {...MINIMUM_POINTS}
                            label={t('bets.minimum')}
                            value={settings.bet_minimum_points}
                            onChange={(value) => typed({ bet_minimum_points: value })}
                        />
                    </SettingRow>
                    <SettingRow label={t('bets.delay')} hint={t('bets.delayHint')}>
                        <Stepper
                            {...DELAY_SECONDS}
                            label={t('bets.delay')}
                            value={settings.bet_delay_seconds}
                            onChange={(value) => typed({ bet_delay_seconds: value })}
                        />
                    </SettingRow>
                </>
            ) : null}
        </div>
    );
}

type Range = 'recent' | 'all';

function Results({ records, betting }: { records: PredictionRecord[]; betting: boolean }) {
    const t = useT();
    const [range, setRange] = useState<Range>('recent');
    const shown = useMemo(() => (range === 'recent' ? withinDays(records, RECENT_DAYS) : records), [records, range]);
    const stats = predictionStats(shown);
    const byStrategy = strategyStats(shown);
    const byChannel = channelStats(shown).slice(0, CHANNELS);
    const widest = Math.max(1, ...byChannel.map((entry) => Math.abs(entry.net)));
    const rate = (value: number | null) => (value === null ? t('bets.noRate') : t('bets.percent', { value }));

    return (
        <Section
            title={t('bets.history')}
            aside={
                records.length === 0 ? null : (
                    <Segments
                        value={range}
                        onChange={setRange}
                        label={t('bets.range')}
                        look="line"
                        options={[
                            { value: 'recent', label: t('bets.recent') },
                            { value: 'all', label: t('bets.all') },
                        ]}
                    />
                )
            }
        >
            {shown.length === 0 ? (
                <Empty title={t('bets.empty')} hint={betting ? t('bets.emptyOn') : t('bets.emptyOff')} />
            ) : (
                <div className="space-y-10 pt-3">
                    <dl className="flex flex-wrap gap-x-14 gap-y-4">
                        <Figure label={t('bets.net')} title={exactCount(stats.net)}>
                            <span className={tone(stats.net)}>{signed(stats.net)}</span>
                        </Figure>
                        <Figure label={t('bets.won')}>{rate(stats.winRate)}</Figure>
                        <Figure label={t('bets.count')}>{formatCount(stats.total)}</Figure>
                        {stats.pending > 0 ? (
                            <Figure label={t('bets.resultPending')}>{formatCount(stats.pending)}</Figure>
                        ) : null}
                        {stats.refunded > 0 ? (
                            <Figure label={t('bets.refunded')}>{formatCount(stats.refunded)}</Figure>
                        ) : null}
                        {stats.unknown > 0 ? (
                            <Figure label={t('bets.unknown')} title={t('bets.unknownHint')}>
                                {formatCount(stats.unknown)}
                            </Figure>
                        ) : null}
                    </dl>

                    <div className="grid grid-cols-2 gap-12">
                        <div>
                            <h3 className="mb-2 font-medium">{t('bets.byChannel')}</h3>
                            <ul>
                                {byChannel.map((entry) => (
                                    <li key={entry.login} className="border-t border-line-soft py-2.5">
                                        <div className="flex items-center gap-4">
                                            <ChannelPicture
                                                channel={{ login: entry.login }}
                                                name={entry.login}
                                                className="-mr-1 size-6 text-meta"
                                            />
                                            <span className="min-w-0 flex-1 truncate">{entry.login}</span>
                                            <span className="text-meta text-ink-faint">
                                                {t(pluralKey('bets.line', entry.bets), {
                                                    bets: entry.bets,
                                                    rate: rate(entry.winRate),
                                                })}
                                            </span>
                                            <span className={`w-20 text-right ${tone(entry.net)}`}>
                                                {signed(entry.net)}
                                            </span>
                                        </div>
                                        <div aria-hidden className="mt-1.5 h-1 rounded-full bg-track/60">
                                            <div
                                                className={`h-full rounded-full ${entry.net < 0 ? 'bg-danger' : 'bg-success'}`}
                                                style={{ width: `${(Math.abs(entry.net) / widest) * 100}%` }}
                                            />
                                        </div>
                                    </li>
                                ))}
                            </ul>
                        </div>
                        {byStrategy.length > 1 ? (
                            <div>
                                <h3 className="mb-2 font-medium">{t('bets.byStrategy')}</h3>
                                <ul>
                                    {byStrategy.map((entry) => (
                                        <li
                                            key={entry.strategy}
                                            className="flex items-baseline gap-4 border-t border-line-soft py-2.5"
                                        >
                                            <span className="min-w-0 flex-1 truncate">
                                                {t(strategyKey(entry.strategy))}
                                            </span>
                                            <span className="text-meta text-ink-faint">
                                                {t(pluralKey('bets.line', entry.bets), {
                                                    bets: entry.bets,
                                                    rate: rate(entry.winRate),
                                                })}
                                            </span>
                                            <span className={`w-20 text-right ${tone(entry.net)}`}>
                                                {signed(entry.net)}
                                            </span>
                                        </li>
                                    ))}
                                </ul>
                            </div>
                        ) : null}
                    </div>

                    <BetTable key={range} records={shown} />
                </div>
            )}
        </Section>
    );
}

function Figure({ label, title, children }: { label: string; title?: string; children: ReactNode }) {
    return (
        <div title={title} className="flex flex-col-reverse">
            <dt className="text-ink-faint">{label}</dt>
            <dd className="text-title font-semibold">{children}</dd>
        </div>
    );
}

/** Every bet, newest first, a page at a time. */
function BetTable({ records }: { records: PredictionRecord[] }) {
    const t = useT();
    const [page, setPage] = useState(0);
    const newest = useMemo(
        () => [...records].sort((a, b) => new Date(b.placed_at).getTime() - new Date(a.placed_at).getTime()),
        [records],
    );
    const pages = Math.max(1, Math.ceil(newest.length / PER_PAGE));
    const current = Math.min(page, pages - 1);
    const cell = 'py-2.5 pr-4 last:pr-0';

    return (
        <div>
            <table className="w-full table-fixed text-left">
                <thead className="text-meta text-ink-faint">
                    <tr>
                        <th className={`${cell} w-24 font-normal roomy:w-28`}>{t('bets.colTime')}</th>
                        <th className={`${cell} w-24 font-normal roomy:w-32`}>{t('bets.colChannel')}</th>
                        <th className={`${cell} font-normal`}>{t('bets.colPrediction')}</th>
                        <th className={`${cell} hidden w-40 font-normal roomy:table-cell`}>{t('bets.colPick')}</th>
                        <th className={`${cell} w-20 text-right font-normal`}>{t('bets.colBet')}</th>
                        <th className={`${cell} w-16 text-right font-normal`}>{t('bets.colOdds')}</th>
                        <th className={`${cell} w-24 text-right font-normal roomy:w-28`}>{t('bets.colResult')}</th>
                    </tr>
                </thead>
                <tbody>
                    {newest.slice(current * PER_PAGE, (current + 1) * PER_PAGE).map((record) => {
                        const net = betNet(record);
                        const decided = record.result === 'WIN' || record.result === 'LOSE';

                        return (
                            <tr key={record.event_id} className="border-t border-line-soft">
                                <td className={`${cell} text-ink-faint`}>{stamp(record.placed_at)}</td>
                                <td className={`${cell} text-ink-soft`}>
                                    <span className="flex min-w-0 items-center gap-2">
                                        <ChannelPicture
                                            channel={{ id: record.channel_id, login: record.channel_login }}
                                            name={record.channel_login}
                                            className="size-5 text-meta"
                                        />
                                        <span className="truncate">{record.channel_login}</span>
                                    </span>
                                </td>
                                <td className={cell}>
                                    <span className="block truncate" title={record.title}>
                                        {record.title}
                                    </span>
                                    {/* A narrow window has no column for the pick. */}
                                    <span
                                        className="block truncate text-ink-soft roomy:hidden"
                                        title={record.outcome_title}
                                    >
                                        {record.outcome_title}
                                    </span>
                                </td>
                                <td
                                    className={`${cell} hidden truncate text-ink-soft roomy:table-cell`}
                                    title={record.outcome_title}
                                >
                                    {record.outcome_title}
                                </td>
                                <td className={`${cell} text-right`}>{formatCount(record.points_bet)}</td>
                                <td className={`${cell} text-right text-ink-soft`}>
                                    {t('bets.odds', { value: record.payout.toFixed(2) })}
                                </td>
                                <td className={`${cell} text-right`}>
                                    {decided ? (
                                        <span className={tone(net)}>
                                            <span className="sr-only">{t(betResultKey(record.result))} </span>
                                            {signed(net)}
                                        </span>
                                    ) : (
                                        <Badge title={record.result === 'UNKNOWN' ? t('bets.unknownHint') : undefined}>
                                            {t(betResultKey(record.result))}
                                        </Badge>
                                    )}
                                </td>
                            </tr>
                        );
                    })}
                </tbody>
            </table>
            {pages > 1 ? (
                <div className="flex items-center justify-end gap-1 pt-3 text-ink-faint">
                    <span className="mr-2">{t('bets.page', { page: current + 1, pages })}</span>
                    <IconAction
                        icon="chevronLeft"
                        label={t('bets.newer')}
                        disabled={current === 0}
                        onClick={() => setPage(current - 1)}
                    />
                    <IconAction
                        icon="chevronRight"
                        label={t('bets.older')}
                        disabled={current === pages - 1}
                        onClick={() => setPage(current + 1)}
                    />
                </div>
            ) : null}
        </div>
    );
}
