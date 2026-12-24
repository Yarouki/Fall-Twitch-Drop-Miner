import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';

import { Segments, CheckLabel } from '../components/controls';
import { CopyButton } from '../components/CopyButton';
import Page from '../components/Page';
import { ActionButton, Empty, Notice, SearchField } from '../components/ui';
import { useT } from '../i18n';
import { api, type LogEntry } from '../lib/api';
import { logTime } from '../lib/format';
import { formatLogLines } from '../lib/logs';
import { onSight, seen } from '../lib/seen';

interface Props {
    entries: LogEntry[];
}

/** Lines the page keeps; older ones fall off the top. */
const KEPT_LINES = 400;

/** Lines that arrive within this many milliseconds are drawn in one render. */
const BATCH_MS = 150;

type Level = 'all' | 'warn' | 'error';

/** The colour of a level: only what went wrong stands out. */
const levelTone: Record<string, string> = {
    ERROR: 'text-danger-ink',
    WARNING: 'text-warn-ink',
    CALL: 'text-ink-faint',
    INFO: 'text-ink-faint',
};

export default function Logs({ entries: initial }: Props) {
    const [entries, setEntries] = useState<LogEntry[]>(initial);
    const [streamError, setStreamError] = useState('');

    const [level, setLevel] = useState<Level>('all');
    const [query, setQuery] = useState('');
    const [follow, setFollow] = useState(true);
    // A message that fits its line is the common case, and 200 of them that wrap
    // into three lines each are hard to read. One line answers most questions;
    // the ones it cannot are one click away.
    const [open, setOpen] = useState<ReadonlySet<number>>(new Set());
    const toggleOpen = (id: number) =>
        setOpen((current) => {
            const next = new Set(current);

            if (next.has(id)) {
                next.delete(id);
            } else {
                next.add(id);
            }

            return next;
        });
    const scroller = useRef<HTMLDivElement>(null);
    const t = useT();

    useEffect(() => {
        // The loader read the lines, so the stream continues exactly where they
        // stop. Nothing is fetched again here.
        const after = initial.at(-1)?.id ?? 0;
        let alive = true;
        let subscription: number | null = null;
        let pending: LogEntry[] = [];
        let flush: ReturnType<typeof setTimeout> | null = null;

        // The backlog arrives in a burst: append it in one render instead of one
        // render per line.
        const flushPending = () => {
            flush = null;
            // Lines that nobody can read wait until the window is seen again.
            if (pending.length === 0 || !seen()) {
                return;
            }

            const batch = pending;
            pending = [];
            setEntries((current) => {
                const known = new Set(current.map((entry) => entry.id));
                const next = batch.filter((entry) => !known.has(entry.id));

                return next.length === 0 ? current : [...current, ...next].slice(-KEPT_LINES);
            });
        };

        const leaveSight = onSight(flushPending);

        const unsubscribe = (id: number) => {
            api.unsubscribeLogs(id).catch((problem: unknown) => console.warn('freeing the log stream failed', problem));
        };

        api.subscribeLogs(after, (entry) => {
            if (!alive) {
                return;
            }
            pending.push(entry);
            if (pending.length > KEPT_LINES) {
                pending.shift();
            }
            if (seen()) {
                flush ??= setTimeout(flushPending, BATCH_MS);
            }
        })
            .then((id) => {
                // The page may have closed while the subscription was set up.
                if (alive) {
                    subscription = id;
                    setStreamError('');
                } else {
                    unsubscribe(id);
                }
            })
            .catch((problem: unknown) => {
                if (alive) {
                    setStreamError(problem instanceof Error ? problem.message : String(problem));
                }
            });

        return () => {
            alive = false;
            leaveSight();
            if (subscription !== null) {
                unsubscribe(subscription);
            }
            if (flush) {
                clearTimeout(flush);
            }
        };
    }, [initial]);

    const visible = useMemo(() => {
        const needle = query.trim().toLowerCase();

        return entries.filter((entry) => {
            if (level === 'error' && entry.level !== 'ERROR') {
                return false;
            }

            if (level === 'warn' && entry.level !== 'ERROR' && entry.level !== 'WARNING') {
                return false;
            }

            return needle === '' || entry.message.toLowerCase().includes(needle);
        });
    }, [entries, level, query]);

    useEffect(() => {
        if (follow && scroller.current) {
            scroller.current.scrollTop = scroller.current.scrollHeight;
        }
    }, [visible, follow]);

    // What the copy button hands over: the lines on screen, never the ones the
    // filter holds back.
    const copyText = formatLogLines(visible);

    return (
        <Page
            title={t('nav.logs')}
            aside={
                <div className="flex items-center gap-2">
                    <CopyButton text={copyText} disabled={visible.length === 0} />
                    <ActionButton icon="trash" label={t('logs.clear')} onClick={() => setEntries([])} />
                </div>
            }
        >
            {streamError ? (
                <div className="mb-5">
                    <Notice tone="error">{streamError}</Notice>
                </div>
            ) : null}

            <div className="mb-4 flex flex-wrap items-center gap-x-5 gap-y-3">
                <Segments
                    value={level}
                    onChange={setLevel}
                    label={t('logs.level')}
                    options={[
                        { value: 'all', label: t('logs.all') },
                        { value: 'warn', label: t('logs.warnings') },
                        { value: 'error', label: t('logs.errors') },
                    ]}
                />
                <CheckLabel checked={follow} onChange={() => setFollow(!follow)} label={t('logs.follow')} />
                <SearchField value={query} onChange={setQuery} label={t('logs.search')} className="ml-auto w-64" />
            </div>

            <div
                ref={scroller}
                className="h-[calc(100dvh-16.5rem)] min-h-72 overflow-y-auto overscroll-contain rounded-xl bg-surface px-5 py-3 font-mono text-meta"
            >
                {visible.length === 0 ? (
                    <Empty title={entries.length === 0 ? t('logs.empty') : t('logs.none')} />
                ) : (
                    // Only a line that ends in an ellipsis opens on a press; a
                    // search opens every line, because the words that matched may be
                    // the ones the line ends before.
                    visible.map((entry) => (
                        <LogLine
                            key={entry.id}
                            entry={entry}
                            expanded={open.has(entry.id) || query.trim() !== ''}
                            forced={query.trim() !== ''}
                            onToggle={toggleOpen}
                        />
                    ))
                )}
            </div>
        </Page>
    );
}

/**
 * One log line. The text stays selectable, so a person can copy a line by
 * hand; only a line whose message is actually cut off at its ellipsis takes a
 * press to open, and the press that ends a text selection is ignored.
 */
function LogLine({
    entry,
    expanded,
    forced,
    onToggle,
}: {
    entry: LogEntry;
    /** The message is wrapped out to its whole length. */
    expanded: boolean;
    /** A search has opened every line, so this one has nothing to fold. */
    forced: boolean;
    onToggle: (id: number) => void;
}) {
    const message = useRef<HTMLSpanElement>(null);
    const [clipped, setClipped] = useState(false);

    // Measure only while the line is drawn as one truncated row: an open line
    // wraps and no longer overflows, so measuring it then would forget that it
    // still has a closed form to return to.
    useEffect(() => {
        if (expanded || forced) {
            return;
        }

        const node = message.current;
        if (!node) {
            return;
        }

        let alive = true;
        const measure = () => {
            if (alive) {
                setClipped(node.scrollWidth > node.clientWidth + 1);
            }
        };

        measure();

        const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure);
        observer?.observe(node);
        window.addEventListener('resize', measure);
        // The web font arrives after the first paint and changes the widths.
        void document.fonts?.ready.then(measure);

        return () => {
            alive = false;
            observer?.disconnect();
            window.removeEventListener('resize', measure);
        };
    }, [expanded, forced, entry.message]);

    const interactive = clipped && !forced;

    const toggle = () => {
        // Dragging over the text is how a person copies it; the click that ends
        // the drag must not fold the line instead.
        if ((window.getSelection()?.toString() ?? '') !== '') {
            return;
        }

        onToggle(entry.id);
    };

    const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
        if (!interactive || (event.key !== 'Enter' && event.key !== ' ')) {
            return;
        }

        event.preventDefault();
        onToggle(entry.id);
    };

    const look = 'flex w-full gap-x-4 py-0.5 text-left whitespace-pre-wrap select-text';
    const line = (
        <>
            <span className="shrink-0 text-ink-faint">{logTime(entry.time)}</span>
            <span className={`w-14 shrink-0 ${levelTone[entry.level] ?? 'text-ink-soft'}`}>{entry.level}</span>
            <span
                ref={message}
                className={`min-w-0 flex-1 text-ink ${expanded ? 'break-words' : 'overflow-hidden text-ellipsis whitespace-nowrap'}`}
            >
                {entry.message}
            </span>
        </>
    );

    if (!interactive) {
        return <div className={look}>{line}</div>;
    }

    return (
        <div
            /* oxlint-disable-next-line jsx-a11y/prefer-tag-over-role --
               a button element makes its text unselectable, and selecting a
               line to copy it is half of why the line stays plain text. */
            role="button"
            tabIndex={0}
            aria-expanded={expanded}
            onClick={toggle}
            onKeyDown={onKeyDown}
            className={`${look} cursor-pointer transition-colors hover:bg-hover`}
        >
            {line}
        </div>
    );
}
