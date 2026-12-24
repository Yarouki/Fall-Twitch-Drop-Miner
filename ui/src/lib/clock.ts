// Time that passes on the page. The React Compiler keeps what a component drew
// until one of its values changes, and a clock read inside a render is no such
// value: "just now" would stay "just now". So the time is a value of its own.

import { useEffect, useEffectEvent, useState } from 'react';

import { onSight, polls } from './seen';

/** How often "5m ago" and "Ready at 12:30" are written again. */
const NOW_MS = 30_000;

/** Whether `at` is less than `span` ago. A time in the future, from a clock that
 *  was wrong once, is not. */
export function within(at: number, span: number): boolean {
    const age = Date.now() - at;

    return age >= 0 && age < span;
}

/** Runs `tick` every `ms` while a person can see the window, and at once when it
 *  comes back. In the tray nothing runs, and minimised or under another window
 *  only while the stream plays. */
export function useEvery(ms: number, tick: () => void): void {
    const onTick = useEffectEvent(tick);

    useEffect(() => {
        const whenSeen = () => {
            if (polls()) {
                onTick();
            }
        };
        const timer = window.setInterval(whenSeen, ms);
        const leave = onSight(whenSeen);

        return () => {
            window.clearInterval(timer);
            leave();
        };
    }, [ms]);
}

/** useNow returns the time and draws the component again as it passes. */
export function useNow(ms: number = NOW_MS): number {
    const [now, setNow] = useState(() => Date.now());
    useEvery(ms, () => setNow(Date.now()));

    return now;
}
