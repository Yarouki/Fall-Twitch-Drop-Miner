import type { LogEntry } from './api';
import { logTime } from './format';

/** formatLogLines turns the lines a person is looking at into one block of text
 *  they can paste into a bug report, an issue or a chat.
 *
 *  The stamp is the one the list draws, so
 *  a pasted line says the same time as the row it came from. The list arrives
 *  oldest first and keeps that order. The last line ends the text, so a paste
 *  adds no empty line of its own. */
export function formatLogLines(entries: LogEntry[]): string {
    return entries.map((entry) => `${logTime(entry.time)} ${entry.level} ${entry.message}`).join('\n');
}
