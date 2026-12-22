// The shape of the balance history chart, as plain numbers, so the drawing
// stays a thin SVG.

import type { BalancePoint } from './api';

/** One balance with its place in the drawing, from 0 to 1. */
export interface ChartPoint extends BalancePoint {
    x: number;
    y: number;
}

export interface ChartGeometry {
    /** The SVG path of the balance line. */
    line: string;
    /** The same line closed along the bottom, for the soft fill under it. */
    area: string;
    min: number;
    max: number;
    from: string;
    to: string;
    points: ChartPoint[];
}

/** Rounds to a tenth of a pixel, which no screen can tell apart. */
function round(value: number): number {
    return Math.round(value * 10) / 10;
}

/** chartGeometry maps balance points onto a width by height box. Time runs
 *  left to right from the first point to the last; the lowest balance sits on
 *  the bottom edge and the highest on the top. A history that never changed
 *  draws a flat line through the middle. Null when there is nothing to draw. */
export function chartGeometry(unordered: BalancePoint[], width: number, height: number): ChartGeometry | null {
    if (unordered.length === 0) {
        return null;
    }

    const points = [...unordered].sort((a, b) => new Date(a.at).getTime() - new Date(b.at).getTime());

    const times = points.map((point) => new Date(point.at).getTime());
    const balances = points.map((point) => point.balance);
    const start = Math.min(...times);
    const span = Math.max(...times) - start;
    const min = Math.min(...balances);
    const max = Math.max(...balances);
    const range = max - min;

    const x = (time: number) => (span === 0 ? 0 : round(((time - start) / span) * width));
    const y = (balance: number) =>
        range === 0 ? round(height / 2) : round(height - ((balance - min) / range) * height);

    const coordinates = points.map((point, index) => `${x(times[index])},${y(point.balance)}`);
    if (points.length === 1) {
        coordinates.push(`${width},${y(points[0].balance)}`);
    }

    const line = `M${coordinates.join(' L')}`;
    const lastX = points.length === 1 ? width : x(times[times.length - 1]);

    return {
        line,
        area: `${line} L${lastX},${height} L0,${height} Z`,
        min,
        max,
        from: points[0].at,
        to: points[points.length - 1].at,
        points: points.map((point, index) => ({
            ...point,
            x: x(times[index]) / width,
            y: y(point.balance) / height,
        })),
    };
}

/** nearestPoint finds the balance closest to a place on the time axis (0 to
 *  1), so the pointer only has to be somewhere over the chart. */
export function nearestPoint({ points }: ChartGeometry, x: number): ChartPoint | undefined {
    return points.reduce<ChartPoint | undefined>(
        (best, point) => (best === undefined || Math.abs(point.x - x) < Math.abs(best.x - x) ? point : best),
        undefined,
    );
}

/** The hours a scale may end on: few enough steps that half of it is a round
 *  number as well. */
const HOUR_STEPS = [1, 2, 4, 6, 8, 12, 16, 24];

/** hourCeiling returns the end of a scale of minutes, on full hours. A day has
 *  no more than 24. */
export function hourCeiling(minutes: number): number {
    return (HOUR_STEPS.find((hours) => hours * 60 >= minutes) ?? 24) * 60;
}
