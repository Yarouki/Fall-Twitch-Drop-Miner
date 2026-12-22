// What a drag in the queue means for the priority list. The queue shows the
// games of the list first and every other game after them, in the order of the
// ranking. Putting a game somewhere says: these games, in this order.

/** priorityAfterMove returns the priority list that makes the queue look like
 *  `shown`, the games in the order after `moved` was dropped.
 *
 *  Every game down to the moved one has to be on the list, or the ranking
 *  would put it elsewhere. Below it, only games that were on the list stay on
 *  it. A listed game the queue does not show (it has no campaign now) keeps
 *  its place. */
export function priorityAfterMove(priority: string[], shown: string[], moved: string): string[] {
    const end = shown.indexOf(moved);
    if (end < 0) {
        return priority;
    }

    const wanted = shown.filter((game, index) => index <= end || priority.includes(game));
    const visible = new Set(shown);
    const next: string[] = [];
    let used = 0;

    for (const game of priority) {
        next.push(visible.has(game) ? wanted[used++] : game);
    }

    return [...next, ...wanted.slice(used)];
}
