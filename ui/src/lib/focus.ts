// Where the keyboard goes when a press takes its own button away. Without this
// it falls back to the top of the window.

const inRow = 'button:not([disabled]), a[href]';

/** The row itself when the keyboard can stand on it, else its first control. */
function target(row: Element | null | undefined): HTMLElement | null {
    if (!(row instanceof HTMLElement)) {
        return null;
    }

    return row.tabIndex >= 0 ? row : row.querySelector<HTMLElement>(inRow);
}

/** Moves the focus from a button to its row, which stays. */
export function focusRow(button: Element): void {
    target(button.closest('li'))?.focus();
}

/** Moves the focus from a button whose row is about to go to the next row, or
 *  to the one before the last, or to the heading of an emptied list. */
export function focusNextRow(button: Element): void {
    const row = button.closest('li');
    const next = target(row?.nextElementSibling) ?? target(row?.previousElementSibling);

    (next ?? row?.closest('section')?.querySelector('h2'))?.focus();
}
