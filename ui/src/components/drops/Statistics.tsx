import { useEffect, useState } from 'react';

import { DayBars } from '../charts';
import { Segments } from '../controls';
import { GameLink } from '../GameLink';
import { Empty, GameCover, Notice, Section, SkeletonRows } from '../ui';
import { useT } from '../../i18n';
import { pluralKey } from '../../lang';
import { api, type Statistics as Answer } from '../../lib/api';
import { hourCeiling } from '../../lib/chart';
import { useNow } from '../../lib/clock';
import { dayName, duration, formatCount } from '../../lib/format';
import { useGameArt } from '../../lib/gameArt';

const ranges = ['7', '30', '90'] as const;
type Range = (typeof ranges)[number];

/** How often the page counts again. Fall writes its watch time once a minute. */
const RECOUNT_MS = 60_000;

/** The games the list draws. */
const GAMES = 12;

const sum = (values: number[]): number => values.reduce((total, value) => total + value, 0);

/** How long Fall watched and what that brought, per day and per game. */
export default function Statistics({ claimed }: { claimed: number }) {
    const t = useT();
    const [range, setRange] = useState<Range>('30');
    const [answer, setAnswer] = useState<Answer | null>(null);
    const [failure, setFailure] = useState('');
    const artOf = useGameArt();
    const now = useNow(RECOUNT_MS);

    useEffect(() => {
        let current = true;
        api.statistics(Number(range))
            .then((next) => {
                if (current) {
                    setAnswer(next);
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
    }, [range, claimed, now, t]);

    if (answer === null) {
        return failure ? <Notice tone="error">{failure}</Notice> : <SkeletonRows rows={5} />;
    }

    const minutes = sum(answer.days.map((day) => day.minutes));
    const drops = sum(answer.days.map((day) => day.drops));
    const dropWords = (count: number) => t(pluralKey('statistics.drops', count), { count: formatCount(count) });
    const mostDrops = Math.max(1, ...answer.days.map((day) => day.drops));
    const mostMinutes = hourCeiling(Math.max(0, ...answer.days.map((day) => day.minutes)));

    return (
        <>
            <div className="mb-10 flex flex-wrap items-end justify-between gap-6">
                <p className="text-lead text-ink-soft">
                    {t('statistics.summary', {
                        time: duration(minutes, t),
                        drops: dropWords(drops),
                        days: range,
                    })}
                    {answer.since && answer.since > (answer.days[0]?.day ?? '') ? (
                        <span className="block text-body text-ink-faint">
                            {t('statistics.since', { day: dayName(answer.since) })}
                        </span>
                    ) : null}
                </p>
                <Segments
                    value={range}
                    onChange={setRange}
                    label={t('statistics.range')}
                    look="line"
                    options={ranges.map((days) => ({ value: days, label: t('statistics.days', { count: days }) }))}
                />
            </div>

            {minutes === 0 && drops === 0 ? (
                <Empty title={t('statistics.empty')} hint={t('statistics.emptyHint')} />
            ) : (
                <div className="space-y-12">
                    <DayBars
                        days={answer.days}
                        value={(day) => day.minutes}
                        max={mostMinutes}
                        maxLabel={duration(mostMinutes, t)}
                        describe={(day) => duration(day.minutes, t)}
                        label={t('statistics.watched')}
                    />
                    <DayBars
                        days={answer.days}
                        value={(day) => day.drops}
                        max={mostDrops}
                        maxLabel={formatCount(mostDrops)}
                        describe={(day) => dropWords(day.drops)}
                        label={t('statistics.claimed')}
                        className="h-20"
                    />

                    <Section title={t('statistics.games')}>
                        <ol>
                            {answer.games.slice(0, GAMES).map((game) => (
                                <li
                                    key={game.game}
                                    className="flex items-center gap-4 border-t border-line-soft py-2.5"
                                >
                                    <GameCover url={game.box_art_url || artOf(game.game)?.box_art_url} />
                                    <p className="min-w-0 flex-1 truncate font-medium">
                                        <GameLink name={game.game} slug={game.game_slug} />
                                    </p>
                                    <p className="w-28 text-right text-ink-soft">{dropWords(game.drops)}</p>
                                    <p className="w-28 text-right text-ink-soft">{duration(game.minutes, t)}</p>
                                </li>
                            ))}
                        </ol>
                    </Section>
                </div>
            )}
        </>
    );
}
