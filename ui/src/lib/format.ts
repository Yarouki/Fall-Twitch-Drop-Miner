// Numbers and times as the interface writes them. The interface is English, so
// the locale is fixed: a German Windows must not put "22. Dez." into an English
// sentence. British English gives a 24-hour clock and the day before the month.

import type { Translate } from '../i18n';
import { translate } from '../lang';
import { happened } from './status';

const LOCALE = 'en-GB';
const MINUTES_PER_DAY = 24 * 60;

const whole = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 0 });
const compact = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 });
const dayAndTime = new Intl.DateTimeFormat(LOCALE, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
});
const dayOnly = new Intl.DateTimeFormat(LOCALE, { weekday: 'short', month: 'short', day: 'numeric' });
const timeOnly = new Intl.DateTimeFormat(LOCALE, { hour: '2-digit', minute: '2-digit' });
const timeWithSeconds = new Intl.DateTimeFormat(LOCALE, { hour: '2-digit', minute: '2-digit', second: '2-digit' });

/** The units a number field writes behind its number: "20%" and "30s". */
export const percentUnit: Intl.NumberFormatOptions = { style: 'unit', unit: 'percent' };
export const secondsUnit: Intl.NumberFormatOptions = { style: 'unit', unit: 'second', unitDisplay: 'narrow' };

/** A whole count. Below a million it keeps its digits; a larger one is compact
 *  ("1.2B"), so a huge total still fits its place. */
export function formatCount(value: number): string {
    if (!Number.isFinite(value)) {
        return '0';
    }

    return (Math.abs(value) >= 1_000_000 ? compact : whole).format(value);
}

/** Every digit of a count, for the title of a compact one. */
export function exactCount(value: number): string {
    return Number.isFinite(value) ? whole.format(value) : '0';
}

/** A count with its direction: +700, -300, 0. */
export function signed(value: number): string {
    const digits = formatCount(Math.abs(value));

    return value > 0 ? `+${digits}` : value < 0 ? `-${digits}` : digits;
}

/** The first visible character of a name, kept whole: a cut at one UTF-16 unit
 *  splits an emoji in half. */
export function initialOf(name: string): string {
    const trimmed = name.trim();
    if (trimmed === '') {
        return '';
    }

    const [first] = new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(trimmed);

    return first.segment;
}

/** Minutes as "2h 15m", and from two days on as "3d 4h". */
export function duration(minutes: number, t: Translate): string {
    if (!Number.isFinite(minutes) || minutes <= 0) {
        return t('common.minutesShort', { value: 0 });
    }

    const total = Math.round(minutes);
    const pair = (large: string, small: string, rest: number) => (rest > 0 ? `${large} ${small}` : large);

    if (total >= 2 * MINUTES_PER_DAY) {
        const hours = Math.floor((total % MINUTES_PER_DAY) / 60);

        return pair(
            t('common.daysShort', { value: Math.floor(total / MINUTES_PER_DAY) }),
            t('common.hoursShort', { value: hours }),
            hours,
        );
    }

    const rest = t('common.minutesShort', { value: total % 60 });

    return total < 60 ? rest : pair(t('common.hoursShort', { value: Math.floor(total / 60) }), rest, total % 60);
}

/** A moment as "9 Dec, 12:30". Rust sends the year 1 or null for a time that
 *  never happened, and that reads as "never". */
export function stamp(value: string | null | undefined): string {
    return happened(value) ? dayAndTime.format(new Date(value)) : translate('common.never');
}

/** A local day (YYYY-MM-DD) as "Tue 22 Dec". The parts are read one by one:
 *  `new Date('2026-12-22')` is midnight in London and another day elsewhere. */
export function dayName(day: string): string {
    const [year, month, date] = day.split('-').map(Number);
    if (!year || !month || !date) {
        return '';
    }

    return dayOnly.format(new Date(year, month - 1, date));
}

/** The time of a log line, to the second. */
export function logTime(value: string): string {
    return timeWithSeconds.format(new Date(value));
}

/** The time of day `minutes` from `now`, with the day when that is another one. */
export function clockAfter(minutes: number, now: number): string {
    const then = new Date(now + minutes * 60_000);

    return (new Date(now).toDateString() === then.toDateString() ? timeOnly : dayAndTime).format(then);
}

/** How long ago a moment was. Older than a day, or ahead of the clock, it is
 *  the date: "3 days ago" in a list of twenty says less than the day. A time
 *  that never happened is an empty string. `now` comes from lib/clock.ts. */
export function elapsed(value: string | null | undefined, t: Translate, now: number): string {
    if (!happened(value)) {
        return '';
    }

    const minutes = Math.floor((now - new Date(value).getTime()) / 60_000);
    if (minutes < 1) {
        return t('common.justNow');
    }
    if (minutes < 60) {
        return t('common.minutesAgo', { count: minutes });
    }
    if (minutes < MINUTES_PER_DAY) {
        return t('common.hoursAgo', { count: Math.floor(minutes / 60) });
    }

    return stamp(value);
}
