import { AnimatePresence, Reorder, useDragControls } from 'motion/react';
import { useId, useRef, useState, type ReactNode } from 'react';

import { Icon } from './icons';
import { useT } from '../i18n';

interface Props {
    /** The values in order. Each one is unique. */
    items: string[];
    /** A drop: the new order and the value that moved. It is called once per
     *  drag, not for every place the row passes. */
    onChange: (next: string[], moved: string) => void;
    label: string;
    /** What a value is called when its new place is read out. */
    nameOf?: (value: string) => string;
    children: (value: string, index: number) => ReactNode;
}

const same = (a: string[], b: string[]): boolean => a.length === b.length && a.every((value, at) => value === b[at]);

/** A list a person puts in order by its handles. Motion moves the rows and
 *  answers the keyboard: Tab reaches the list, the arrows walk it, Space picks
 *  a row up and puts it down, Escape puts it back. */
export default function SortableList({ items, onChange, label, nameOf = (value) => value, children }: Props) {
    const t = useT();
    // The order while a row is held. Whoever uses the list hears of it once,
    // when the row is put down.
    const [draft, setDraft] = useState<string[] | null>(null);
    const held = useRef<{ from: string[]; order: string[]; moved: string } | null>(null);
    const [spoken, setSpoken] = useState('');
    const help = useId();

    // The list goes on living while a row is held: what left it leaves the
    // order too, and what is new joins at the end.
    const upToDate = (order: string[]) => [
        ...order.filter((value) => items.includes(value)),
        ...items.filter((value) => !order.includes(value)),
    ];
    const shown = draft ? upToDate(draft) : items;

    const move = (next: string[], moved: string) => {
        held.current = { from: held.current?.from ?? shown, order: next, moved };
        setDraft(next);
        setSpoken(t('sort.moved', { name: nameOf(moved), place: next.indexOf(moved) + 1, count: next.length }));
    };

    const putDown = (cancelled: boolean) => {
        const last = held.current;
        held.current = null;
        setDraft(null);
        if (last && !cancelled && !same(last.order, last.from) && items.includes(last.moved)) {
            onChange(upToDate(last.order), last.moved);
        }
    };

    return (
        <>
            <Reorder.Group
                as="ol"
                axis="y"
                values={shown}
                onReorder={move}
                aria-label={label}
                aria-describedby={help}
                className="relative"
            >
                <AnimatePresence initial={false}>
                    {shown.map((value, index) => (
                        <SortableRow key={value} value={value} onPutDown={putDown}>
                            {children(value, index)}
                        </SortableRow>
                    ))}
                </AnimatePresence>
            </Reorder.Group>
            <p id={help} className="sr-only">
                {t('sort.help')}
            </p>
            <p aria-live="assertive" className="sr-only">
                {spoken}
            </p>
        </>
    );
}

function SortableRow({
    value,
    onPutDown,
    children,
}: {
    value: string;
    onPutDown: (cancelled: boolean) => void;
    children: ReactNode;
}) {
    const t = useT();
    const controls = useDragControls();
    // Motion tells nobody when the keyboard puts a row down, so the row follows
    // the same keys: Space takes it and puts it down, Escape and leaving the
    // row end it.
    const grabbed = useRef(false);

    const release = (cancelled: boolean) => {
        grabbed.current = false;
        // Motion answers the same key, and an Escape hands the old order back.
        // The row is down once every handler of the key has run.
        window.setTimeout(() => onPutDown(cancelled), 0);
    };

    return (
        <Reorder.Item
            value={value}
            dragListener={false}
            dragControls={controls}
            onDragEnd={() => onPutDown(false)}
            onKeyDown={(event) => {
                // Motion leaves a key with a modifier alone, so this does too.
                const modified = event.ctrlKey || event.altKey || event.metaKey || event.shiftKey;
                if (event.target !== event.currentTarget || event.repeat || modified) {
                    return;
                }
                if (event.key === ' ' && !grabbed.current) {
                    grabbed.current = true;
                } else if (grabbed.current && (event.key === ' ' || event.key === 'Escape')) {
                    release(event.key === 'Escape');
                }
            }}
            onBlur={() => {
                if (grabbed.current) {
                    release(false);
                }
            }}
            aria-roledescription={t('sort.role')}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0, transition: { duration: 0.12 } }}
            whileDrag={{
                scale: 1.015,
                backgroundColor: 'var(--color-raised)',
                boxShadow: 'var(--shadow-pop)',
            }}
            transition={{ type: 'spring', stiffness: 520, damping: 42 }}
            className="group/row relative -mx-3 flex items-center rounded-lg pr-3 transition-colors hover:bg-hover"
        >
            <span
                aria-hidden
                title={t('sort.handle')}
                onPointerDown={(event) => controls.start(event)}
                // The press would start a text selection under the rows it passes.
                onMouseDown={(event) => event.preventDefault()}
                className="grid w-8 shrink-0 cursor-grab touch-none place-items-center self-stretch text-ink-faint opacity-50 transition-opacity group-hover/row:opacity-100 active:cursor-grabbing"
            >
                <Icon name="grip" className="size-4" />
            </span>
            <div className="min-w-0 flex-1">{children}</div>
        </Reorder.Item>
    );
}
