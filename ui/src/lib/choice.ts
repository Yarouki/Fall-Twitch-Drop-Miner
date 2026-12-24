// Which part of a page was open last. The window is taken down after a minute in
// the tray (src-tauri/src/window.rs), so what the next one should find again
// cannot live in the page alone.

/** The choice kept under `key`, or the first of `options`. */
export function keptChoice<T extends string>(key: string, options: readonly [T, ...T[]]): T {
    try {
        const kept = localStorage.getItem(key);

        return options.find((option) => option === kept) ?? options[0];
    } catch {
        return options[0];
    }
}

export function keepChoice(key: string, choice: string): void {
    try {
        localStorage.setItem(key, choice);
    } catch {
        // Without storage the choice holds until the window closes.
    }
}
