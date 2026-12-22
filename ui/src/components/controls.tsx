import { Checkbox, CheckboxIndicator } from '@ui-sdk/react/checkbox';
import {
    NumberInput,
    NumberInputControl,
    NumberInputDecrement,
    NumberInputGroup,
    NumberInputIncrement,
} from '@ui-sdk/react/number-input';
import { SegmentedControl, SegmentedControlIndicator, SegmentedControlItem } from '@ui-sdk/react/segmented-control';
import { Switch, SwitchThumb } from '@ui-sdk/react/switch';
import type { ReactNode } from 'react';

import { Icon } from './icons';
import { useT } from '../i18n';
import { language } from '../lang';

const settingRow = 'flex items-center justify-between gap-10 border-t border-line-soft py-4';
const settingHint = 'mt-0.5 block max-w-prose text-pretty text-ink-faint';

/** One setting: its name and what it does on the left, its control on the
 *  right. */
export function SettingRow({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
    return (
        <div className={settingRow}>
            <div className="min-w-0">
                <p className="font-medium">{label}</p>
                {hint ? <p className={settingHint}>{hint}</p> : null}
            </div>
            <div className="shrink-0">{children}</div>
        </div>
    );
}

/** A setting that is on or off. The whole row is the target. */
export function ToggleRow({
    checked,
    onChange,
    label,
    hint,
}: {
    checked: boolean;
    onChange: (value: boolean) => void;
    label: string;
    hint?: string;
}) {
    return (
        <label className={`cursor-pointer ${settingRow}`}>
            <span className="min-w-0">
                <span className="block font-medium">{label}</span>
                {hint ? <span className={settingHint}>{hint}</span> : null}
            </span>
            <Switch
                checked={checked}
                onCheckedChange={onChange}
                className="inline-flex h-6 w-10 shrink-0 items-center rounded-full border border-edge bg-track px-[2px] transition-colors duration-200 data-checked:border-transparent data-checked:bg-accent"
            >
                <SwitchThumb className="size-4.5 rounded-full bg-ink-soft shadow-sm transition duration-200 ease-out-strong data-checked:translate-x-4 data-checked:bg-on-accent" />
            </Switch>
        </label>
    );
}

/** A small checkbox with its word beside it, for a filter bar. */
export function CheckLabel({ checked, onChange, label }: { checked: boolean; onChange: () => void; label: string }) {
    return (
        <label className="flex cursor-pointer items-center gap-2 py-1 whitespace-nowrap text-ink-soft transition-colors hover:text-ink">
            <Checkbox
                checked={checked}
                onCheckedChange={onChange}
                className="grid size-4.5 place-items-center rounded border border-edge bg-surface transition-colors data-checked:border-accent data-checked:bg-accent"
            >
                <CheckboxIndicator className="text-on-accent">
                    <Icon name="check" className="size-3.5" />
                </CheckboxIndicator>
            </Checkbox>
            {label}
        </label>
    );
}

/** A choice of a few, with a raised piece that slides to the one that is on. As
 *  a line it is plain words with a stroke under the chosen one, for a time span
 *  beside a choice that matters more. */
export function Segments<Value extends string>({
    value,
    onChange,
    options,
    label,
    look = 'raised',
}: {
    value: Value;
    onChange: (value: Value) => void;
    options: { value: Value; label: string }[];
    label: string;
    look?: 'raised' | 'line';
}) {
    return (
        <SegmentedControl
            value={value}
            onValueChange={(next) => next && onChange(next as Value)}
            aria-label={label}
            data-look={look}
        >
            <SegmentedControlIndicator />
            {options.map((option) => (
                <SegmentedControlItem key={option.value} value={option.value}>
                    {option.label}
                </SegmentedControlItem>
            ))}
        </SegmentedControl>
    );
}

/** A number with a step to either side. */
export function Stepper({
    value,
    min,
    max,
    step = 1,
    unit,
    onChange,
    label,
}: {
    value: number;
    min: number;
    max: number;
    /** Counted from `min`, as the control snaps a typed value to the grid. */
    step?: number;
    /** What the number counts, written behind it. See lib/format.ts. */
    unit?: Intl.NumberFormatOptions;
    onChange: (value: number) => void;
    label: string;
}) {
    const t = useT();
    const side =
        'grid w-8 shrink-0 place-items-center text-ink-faint transition-colors hover:bg-hover hover:text-ink disabled:opacity-40';

    return (
        <NumberInput
            value={value}
            min={min}
            max={max}
            step={step}
            format={unit}
            locale={language}
            // An empty field is a number on its way. Left empty, it goes back to
            // the last one.
            onValueChange={(next) => next !== null && onChange(next)}
        >
            <NumberInputGroup className="flex h-9 w-40 items-stretch overflow-hidden rounded-lg border border-line bg-surface">
                <NumberInputDecrement aria-label={t('common.decrease', { name: label })} className={side}>
                    <Icon name="minus" className="size-3.5" />
                </NumberInputDecrement>
                <NumberInputControl aria-label={label} className="min-w-0 flex-1 bg-transparent text-center text-ink" />
                <NumberInputIncrement aria-label={t('common.increase', { name: label })} className={side}>
                    <Icon name="plus" className="size-3.5" />
                </NumberInputIncrement>
            </NumberInputGroup>
        </NumberInput>
    );
}
