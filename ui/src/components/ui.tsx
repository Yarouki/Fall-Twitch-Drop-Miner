import { Avatar, AvatarFallback, AvatarImage } from '@ui-sdk/react/avatar';
import { Button } from '@ui-sdk/react/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@ui-sdk/react/tooltip';
import { useState, type ComponentProps, type ReactNode } from 'react';

import { Icon, iconStroke, type IconName } from './icons';
import { useT } from '../i18n';
import { coverUrl } from '../lib/cover';
import { initialOf } from '../lib/format';
import { httpsLink } from '../lib/twitch';

/** The application's name, wherever the chrome writes it. */
export const appName = 'Fall';

/* A page picks its text and its rows from here and from the sizes in app.css,
   so no page grows a look of its own. */

/** What a row names. */
export const rowName = 'truncate font-medium text-ink';
/** The quiet line under a row's name. */
export const rowMeta = 'truncate text-meta text-ink-faint';
/** A row that answers the pointer. It reaches past the text column on both
 *  sides, so its text stays on the edge of the headings. */
export const row = '-mx-3 flex items-center gap-3 rounded-lg px-3 py-2 transition-colors hover:bg-hover';
/** A link inside running text or a row. */
export const textLink = 'underline-offset-3 hover:underline';
/** A field of its own, and the search field. */
export const field =
    'h-9 w-full min-w-0 rounded-lg border border-line bg-surface px-3 text-ink transition-colors placeholder:text-ink-faint hover:bg-raised focus:bg-surface';

const press = 'transition duration-150 active:scale-[0.97] motion-reduce:active:scale-100';
const refused =
    'disabled:cursor-not-allowed disabled:opacity-40 aria-disabled:cursor-not-allowed aria-disabled:opacity-40';

/** The looks of a button with a word on it. */
const buttonLooks = {
    primary: 'bg-ink text-on-ink hover:bg-white',
    secondary: 'bg-raised text-ink hover:bg-track',
    quiet: 'text-ink-soft hover:bg-hover hover:text-ink',
    danger: 'text-ink-soft hover:bg-danger-soft hover:text-danger-ink',
};

function buttonLook(variant: keyof typeof buttonLooks): string {
    return `inline-flex h-9 items-center justify-center gap-2 rounded-lg px-3.5 font-medium whitespace-nowrap ${press} ${refused} ${buttonLooks[variant]}`;
}

/** A ring that turns while something is running. */
export function Spinner({ className = 'size-4' }: { className?: string }) {
    return (
        <svg className={`shrink-0 animate-spin ${className}`} viewBox="0 0 24 24" fill="none" aria-hidden>
            <circle cx="12" cy="12" r="9" stroke="currentColor" strokeOpacity="0.25" strokeWidth={iconStroke} />
            <path d="M21 12a9 9 0 0 0-9-9" stroke="currentColor" strokeWidth={iconStroke} strokeLinecap="round" />
        </svg>
    );
}

/** A button that runs one action. While the promise its press returned is
 *  open, it ignores further presses, keeps focus and tells screen readers that
 *  it is busy. */
export function ActionButton({
    variant = 'secondary',
    icon,
    label,
    busyLabel,
    className = '',
    ...props
}: Omit<ComponentProps<typeof Button>, 'children' | 'className'> & {
    variant?: keyof typeof buttonLooks;
    icon?: IconName;
    label: string;
    busyLabel?: string;
    className?: string;
}) {
    const t = useT();

    return (
        <Button {...props} className={`${buttonLook(variant)} ${className}`} pendingAnnouncement={t('common.working')}>
            {(state) => (
                <>
                    {state.pending ? <Spinner /> : icon ? <Icon name={icon} /> : null}
                    {state.pending ? (busyLabel ?? label) : label}
                </>
            )}
        </Button>
    );
}

/** A few words that appear beside what the pointer or the keyboard rests on. */
export function Hint({ title, text, side }: { title: string; text?: string; side?: 'top' | 'bottom' }) {
    return (
        <TooltipContent side={side} sideOffset={6} collisionPadding={8}>
            <p className="font-medium">{title}</p>
            {text ? <p className="text-ink-soft">{text}</p> : null}
        </TooltipContent>
    );
}

/** A small mark at the end of a row. */
export const rowIconLook = 'size-8 rounded-lg text-ink-faint hover:bg-hover hover:text-ink';
export const rowDangerLook = 'size-8 rounded-lg text-ink-faint hover:bg-danger-soft hover:text-danger-ink';

/** A button that is only a mark. A tooltip and the screen reader say its name. */
export function IconAction({
    icon,
    label,
    hint,
    hintSide,
    look = 'size-9 rounded-lg text-ink-soft hover:bg-hover hover:text-ink',
    iconClass = 'size-4.5',
    ...props
}: Omit<ComponentProps<typeof Button>, 'children' | 'className'> & {
    icon: IconName;
    label: string;
    /** One line under the name, for a press whose effect the name leaves open. */
    hint?: string;
    /** Where the tooltip opens, when its usual place would cover something. */
    hintSide?: 'top' | 'bottom';
    look?: string;
    iconClass?: string;
}) {
    const t = useT();

    return (
        <Tooltip>
            <TooltipTrigger
                render={
                    <Button
                        {...props}
                        aria-label={label}
                        className={`grid shrink-0 place-items-center ${press} ${refused} ${look}`}
                        pendingAnnouncement={t('common.working')}
                    >
                        {(state) =>
                            state.pending ? (
                                <Spinner className={iconClass} />
                            ) : (
                                <Icon name={icon} className={iconClass} />
                            )
                        }
                    </Button>
                }
            />
            <Hint title={label} text={hint} side={hintSide} />
        </Tooltip>
    );
}

/* Box art: the box a cover fills, and the pixels it asks Twitch's CDN for. The
   request is twice the box, so a 2x screen gets its own pixels and never the
   600x800 original. */
const covers = {
    hero: { box: 'h-52 w-39 rounded-xl roomy:h-64 roomy:w-48', width: 384, height: 512 },
    tile: { box: 'aspect-3/4 w-full rounded-md', width: 216, height: 288 },
    card: { box: 'h-16 w-12 rounded-md', width: 96, height: 128 },
    bar: { box: 'h-12 w-9 rounded-md', width: 72, height: 96 },
    row: { box: 'h-10 w-7.5 rounded', width: 60, height: 80 },
};

/** A picture that fades in once it is there and keeps its box until then, so
 *  nothing on the page moves or flashes. */
export function Picture({ src, className }: { src: string; className: string }) {
    const [seen, setSeen] = useState<{ src: string; loaded: boolean } | null>(null);
    const known = seen?.src === src ? seen : null;

    if (src === '' || known?.loaded === false) {
        return <span aria-hidden className={`${className} block shrink-0 bg-raised`} />;
    }

    return (
        <span aria-hidden className={`${className} block shrink-0 overflow-hidden bg-raised`}>
            <img
                src={src}
                alt=""
                loading="lazy"
                decoding="async"
                draggable={false}
                onLoad={() => setSeen({ src, loaded: true })}
                onError={() => setSeen({ src, loaded: false })}
                className={`size-full object-cover transition-opacity duration-300 ${known ? '' : 'opacity-0'}`}
            />
        </span>
    );
}

/** GameCover draws the art of a game. The name beside it is the fact, so a
 *  screen reader reads that and not the picture. */
export function GameCover({ url, size = 'row' }: { url?: string; size?: keyof typeof covers }) {
    const { box, width, height } = covers[size];

    return <Picture src={coverUrl(url ?? '', width, height)} className={box} />;
}

/** RewardPicture draws what a drop gives. Those pictures are square and come
 *  in one size. */
export function RewardPicture({ url, className = 'size-11 rounded-lg' }: { url?: string; className?: string }) {
    return <Picture src={httpsLink(url ?? '') ?? ''} className={className} />;
}

/** ChannelAvatar draws a Twitch account's picture, with the first letter of
 *  its name while the picture loads or when Twitch named none. */
export function ChannelAvatar({
    url,
    name,
    className = 'size-8 text-meta',
}: {
    url: string;
    name: string;
    className?: string;
}) {
    const source = httpsLink(url);

    return (
        <Avatar
            aria-hidden
            className={`grid shrink-0 place-items-center overflow-hidden rounded-full bg-accent-soft font-semibold text-accent-ink ${className}`}
        >
            {source ? <AvatarImage src={source} alt="" className="size-full object-cover" /> : null}
            <AvatarFallback>{initialOf(name).toUpperCase()}</AvatarFallback>
        </Avatar>
    );
}

/** Three bars that move while Fall watches, as a player marks the track that
 *  is on. Bars at rest mean paused. */
export function Equalizer({ moving, className = 'size-3.5' }: { moving: boolean; className?: string }) {
    return (
        <span aria-hidden className={`flex shrink-0 items-end justify-between text-accent ${className}`}>
            {/* Whole steps of the animation, 33 and 18, so the bars move in the same picture. */}
            {['0s', '-0.55s', '-0.3s'].map((delay) => (
                <span
                    key={delay}
                    style={{ animationDelay: delay }}
                    className={`h-full w-[22%] origin-bottom rounded-full bg-current ${
                        moving ? 'motion-safe:animate-equalize motion-reduce:scale-y-60' : 'scale-y-30'
                    }`}
                />
            ))}
        </span>
    );
}

/** The mark of a live or an offline channel. */
export function LiveDot({ live }: { live: boolean }) {
    return <span aria-hidden className={`size-1.5 shrink-0 rounded-full ${live ? 'bg-success' : 'bg-track'}`} />;
}

/** A search field: the mark says what it does, the clear button undoes it. */
export function SearchField({
    value,
    onChange,
    label,
    className = '',
}: {
    value: string;
    onChange: (value: string) => void;
    label: string;
    className?: string;
}) {
    const t = useT();

    return (
        <div className={`relative ${className}`}>
            <Icon
                name="search"
                className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-ink-faint"
            />
            <input
                type="search"
                value={value}
                onChange={(event) => onChange(event.target.value)}
                placeholder={label}
                aria-label={label}
                autoComplete="off"
                spellCheck={false}
                className={`${field} pr-9 pl-9 [&::-webkit-search-cancel-button]:appearance-none`}
            />
            {value ? (
                <button
                    type="button"
                    onClick={() => onChange('')}
                    aria-label={t('common.clear')}
                    className="absolute top-1/2 right-1.5 grid size-6 -translate-y-1/2 place-items-center rounded-md text-ink-faint transition-colors hover:bg-hover hover:text-ink"
                >
                    <Icon name="x" className="size-3.5" />
                </button>
            ) : null}
        </div>
    );
}

const tones = {
    neutral: 'bg-raised text-ink-soft',
    accent: 'bg-accent-soft text-accent-ink',
    success: 'bg-success-soft text-success-ink',
    warn: 'bg-warn-soft text-warn-ink',
    danger: 'bg-danger-soft text-danger-ink',
};

/** A short label. The tone carries the meaning, the shape stays the same. */
export function Badge({
    tone = 'neutral',
    children,
    title,
}: {
    tone?: keyof typeof tones;
    children: ReactNode;
    title?: string;
}) {
    return (
        <span
            title={title}
            className={`inline-flex shrink-0 items-center rounded px-1.5 py-px text-meta font-medium ${tones[tone]}`}
        >
            {children}
        </span>
    );
}

/** Rows that keep the shape of what is coming. */
export function SkeletonRows({ rows = 3, className = '' }: { rows?: number; className?: string }) {
    return (
        <div className={`space-y-4 motion-safe:animate-pulse ${className}`} aria-hidden>
            {Array.from({ length: rows }, (_, index) => (
                <div key={index} className="flex items-center gap-3">
                    <span className="h-10 w-7.5 rounded bg-raised" />
                    <span className="space-y-2">
                        <span className="block h-3 w-40 rounded bg-raised" />
                        <span className="block h-2.5 w-24 rounded bg-surface" />
                    </span>
                </div>
            ))}
        </div>
    );
}

/** Nothing to show: what that means, and optionally what to do about it. */
export function Empty({ title, hint, action }: { title: string; hint?: string; action?: ReactNode }) {
    return (
        <div className="flex flex-col items-start gap-1 py-6">
            <p className="font-medium text-ink-soft">{title}</p>
            {hint ? <p className="max-w-md text-pretty text-ink-faint">{hint}</p> : null}
            {action ? <div className="mt-3">{action}</div> : null}
        </div>
    );
}

/** A tick that appears after a write lands. It keeps its place, so the line it
 *  sits on never moves. */
export function SavedMark({ saved }: { saved: boolean }) {
    const t = useT();

    return (
        <span
            aria-live="polite"
            className={`flex items-center gap-1.5 text-meta font-medium text-success-ink transition-opacity duration-300 ${saved ? '' : 'opacity-0'}`}
        >
            <Icon name="check" className="size-3.5" />
            {saved ? t('common.saved') : null}
        </span>
    );
}

/** A titled block of a page. */
export function Section({
    title,
    hint,
    aside,
    children,
    className = '',
}: {
    title: string;
    /** One line under the title that says what the block is for. */
    hint?: ReactNode;
    aside?: ReactNode;
    children: ReactNode;
    className?: string;
}) {
    return (
        <section className={`min-w-0 ${className}`}>
            <div className="mb-3">
                <div className="flex min-h-6 items-center justify-between gap-3">
                    {/* The keyboard lands here when the last row under it goes. */}
                    <h2 tabIndex={-1} className="rounded text-lead font-semibold">
                        {title}
                    </h2>
                    {aside}
                </div>
                {hint ? <p className="mt-0.5 max-w-prose text-pretty text-ink-faint">{hint}</p> : null}
            </div>
            {children}
        </section>
    );
}

/** A sentence that needs attention, said to a screen reader as well. */
export function Notice({ tone, children }: { tone: 'warning' | 'error'; children: ReactNode }) {
    return (
        <p
            aria-live="polite"
            className={`flex items-start gap-2.5 rounded-lg px-3.5 py-2.5 ${tone === 'error' ? tones.danger : tones.warn}`}
        >
            <Icon name="alert" className="mt-0.5 size-4" />
            <span className="min-w-0 text-pretty select-text [overflow-wrap:anywhere]">{children}</span>
        </p>
    );
}

/** The control under a list that holds more rows than it draws. */
export function ShowMore({ open, count, onToggle }: { open: boolean; count: number; onToggle: () => void }) {
    const t = useT();

    return (
        <button
            type="button"
            aria-expanded={open}
            onClick={onToggle}
            className="mt-1 flex items-center gap-1.5 rounded-lg py-1.5 text-ink-faint transition-colors hover:text-ink"
        >
            <Icon
                name="chevronDown"
                className={`size-4 transition-transform duration-200 ${open ? 'rotate-180' : ''}`}
            />
            {open ? t('common.showLess') : t('common.showMore', { count })}
        </button>
    );
}
