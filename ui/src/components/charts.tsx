import { useId, useState, type PointerEvent } from 'react';

import { useT } from '../i18n';
import type { BalancePoint, DayStatistics } from '../lib/api';
import { chartGeometry, nearestPoint } from '../lib/chart';
import { dayName, formatCount, stamp } from '../lib/format';

/** What the pointer rests on, in words, above the drawing. `at` is the place
 *  on the time axis, from 0 to 1; near an edge the box turns inwards. */
function Readout({ at, title, value }: { at: number; title: string; value: string }) {
    const turn = at < 0.12 ? '' : at > 0.88 ? '-translate-x-full' : '-translate-x-1/2';

    return (
        <div
            className={`pointer-events-none absolute bottom-full z-10 mb-1.5 rounded-lg border border-line bg-raised px-2.5 py-1.5 text-meta whitespace-nowrap shadow-pop ${turn}`}
            style={{ left: `${at * 100}%` }}
        >
            <span className="font-medium text-ink">{value}</span>
            <span className="ml-2 text-ink-faint">{title}</span>
        </div>
    );
}

/** One measure per day as bars. Two measures are two of these under each other
 *  and never two scales in one drawing. */
export function DayBars({
    days,
    value,
    max,
    maxLabel,
    describe,
    label,
    className = 'h-40',
}: {
    days: DayStatistics[];
    value: (day: DayStatistics) => number;
    max: number;
    /** What the line at the top of the scale is worth. */
    maxLabel: string;
    /** The value of one day in words. */
    describe: (day: DayStatistics) => string;
    label: string;
    className?: string;
}) {
    const [over, setOver] = useState<number | null>(null);
    const hovered = over === null ? null : days[over];

    return (
        <figure>
            <figcaption className="mb-6 font-medium">{label}</figcaption>
            <div className={`relative ${className}`} onPointerLeave={() => setOver(null)}>
                <span aria-hidden className="absolute inset-x-0 top-0 border-t border-line-soft" />
                <span aria-hidden className="absolute -top-5 right-0 text-meta text-ink-faint">
                    {maxLabel}
                </span>
                {hovered && over !== null ? (
                    <Readout at={(over + 0.5) / days.length} title={dayName(hovered.day)} value={describe(hovered)} />
                ) : null}
                <ul className="flex h-full items-end gap-0.5 border-b border-line">
                    {days.map((day, index) => {
                        const share = Math.min(1, value(day) / max);

                        return (
                            // The whole column answers the pointer, not only the bar in it.
                            <li
                                key={day.day}
                                aria-label={`${dayName(day.day)}: ${describe(day)}`}
                                onPointerEnter={() => setOver(index)}
                                className="flex h-full min-w-0 flex-1 items-end justify-center"
                            >
                                <span
                                    className={`block w-full max-w-6 rounded-t bg-accent transition-[height,opacity] duration-500 ease-out-strong ${
                                        over === null || over === index ? '' : 'opacity-45'
                                    }`}
                                    style={{ height: share === 0 ? 0 : `max(3px, ${share * 100}%)` }}
                                />
                            </li>
                        );
                    })}
                </ul>
            </div>
            <div aria-hidden className="mt-1.5 flex justify-between text-meta text-ink-faint">
                <span>{dayName(days[0]?.day ?? '')}</span>
                <span>{dayName(days.at(-1)?.day ?? '')}</span>
            </div>
        </figure>
    );
}

/** The drawing box of the line, in SVG units; it scales to its place. */
const WIDTH = 600;
const HEIGHT = 160;

/** A balance over time, with the nearest reading under the pointer. */
export function BalanceLine({ points, label }: { points: BalancePoint[]; label: string }) {
    const t = useT();
    const fill = useId();
    const [over, setOver] = useState<number | null>(null);
    const geometry = chartGeometry(points, WIDTH, HEIGHT);
    if (!geometry) {
        return null;
    }

    const reading = over === null ? undefined : nearestPoint(geometry, over);
    const follow = (event: PointerEvent<HTMLDivElement>) => {
        const box = event.currentTarget.getBoundingClientRect();
        setOver((event.clientX - box.left) / box.width);
    };

    return (
        <figure>
            <div className="mb-3 flex justify-between text-meta text-ink-faint">
                <span>{t('points.highest', { count: formatCount(geometry.max) })}</span>
            </div>
            <div className="relative" onPointerMove={follow} onPointerLeave={() => setOver(null)}>
                <svg
                    viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
                    preserveAspectRatio="none"
                    className="h-44 w-full overflow-visible text-accent"
                    role="img"
                    aria-label={label}
                >
                    <defs>
                        <linearGradient id={fill} x1="0" y1="0" x2="0" y2="1">
                            <stop offset="0" stopColor="currentColor" stopOpacity="0.2" />
                            <stop offset="1" stopColor="currentColor" stopOpacity="0" />
                        </linearGradient>
                    </defs>
                    <path d={geometry.area} fill={`url(#${fill})`} />
                    <path
                        d={geometry.line}
                        fill="none"
                        stroke="currentColor"
                        strokeWidth={2}
                        strokeLinejoin="round"
                        strokeLinecap="round"
                        vectorEffect="non-scaling-stroke"
                    />
                </svg>
                {reading ? (
                    <>
                        <span
                            aria-hidden
                            className="pointer-events-none absolute inset-y-0 w-px bg-line"
                            style={{ left: `${reading.x * 100}%` }}
                        />
                        <span
                            aria-hidden
                            className="pointer-events-none absolute -mt-1.25 -ml-1.25 size-2.5 rounded-full bg-accent ring-2 ring-canvas"
                            style={{ left: `${reading.x * 100}%`, top: `${reading.y * 100}%` }}
                        />
                        <Readout at={reading.x} title={stamp(reading.at)} value={formatCount(reading.balance)} />
                    </>
                ) : null}
            </div>
            <div className="mt-2 flex justify-between text-meta text-ink-faint">
                <span>{stamp(geometry.from)}</span>
                <span>{t('points.lowest', { count: formatCount(geometry.min) })}</span>
                <span>{stamp(geometry.to)}</span>
            </div>
        </figure>
    );
}
