// Changes on their way to Rust when a page closes. A page that opens reads its
// lists from Rust, so it waits for them: read too early, it would show the old
// lists and save the next change on top of them.

let last: Promise<unknown> = Promise.resolve();

/** Remembers a save that is under way. */
export function track(save: Promise<void>): void {
    last = Promise.allSettled([last, save]);
}

/** Resolves when every save so far has ended. */
export async function settled(): Promise<void> {
    await last;
}
