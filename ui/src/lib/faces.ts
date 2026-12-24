// The name and picture of every channel the interface shows. The miner knows
// most channels by login or ID only, so this asks Twitch for the rest, gathers
// what several places want into one question, and keeps the answers.

import { useCallback, useEffect, useSyncExternalStore } from 'react';

import { api, type ChannelFace } from './api';
import { within } from './clock';
import { seen } from './seen';

const KEY = 'fall.faces';
/** Places that draw at the same time ask within this many milliseconds. */
const GATHER_MS = 40;
/** How often a window in the tray looks whether it is back on screen. */
const UNSEEN_MS = 5000;
/** The wait before a failed read is tried again. It doubles with every failure
 *  in a row, up to the longest wait. */
const RETRY_MS = 60_000;
const LONGEST_RETRY_MS = 15 * 60_000;
/** A channel Twitch did not name is asked for again after this. */
const MISSED_MS = 60 * 60_000;
/** A picture older than this is still shown, but asked for again. */
const STALE_MS = 7 * 24 * 60 * 60 * 1000;
/** The IDs and the logins one question may name, each on its own. */
const PER_QUESTION = 100;
/** The channels kept between starts, the last seen first. */
const KEPT = 600;

/** What is known about a channel before Twitch is asked. */
export interface ChannelRef {
    id?: string;
    login?: string;
}

interface Entry {
    face: ChannelFace;
    readAt: number;
}

type Known = ReadonlyMap<string, Entry>;

export interface Faces {
    of: (channel: ChannelRef) => ChannelFace | undefined;
    ask: (channels: ChannelRef[]) => void;
    /** Takes over what another read already knows. */
    remember: (faces: ChannelFace[]) => void;
    subscribe: (listener: () => void) => () => void;
    snapshot: () => Known;
}

const idKey = (id: string): string => `id:${id}`;
const loginKey = (login: string): string => `login:${login.trim().toLowerCase()}`;

/** The one key a channel is asked by. The ID stays when a channel is renamed. */
function keyOf({ id, login }: ChannelRef): string {
    return id ? idKey(id) : login ? loginKey(login) : '';
}

function lookUp(known: Known, { id, login }: ChannelRef): Entry | undefined {
    return (id ? known.get(idKey(id)) : undefined) ?? (login ? known.get(loginKey(login)) : undefined);
}

function isEntry(value: unknown): value is Entry {
    const { face, readAt } = (value ?? {}) as Partial<Entry>;

    return (
        typeof readAt === 'number' &&
        typeof face === 'object' &&
        face !== null &&
        [face.id, face.login, face.display_name, face.profile_image_url].every((part) => typeof part === 'string')
    );
}

function stored(storage: Pick<Storage, 'getItem'>): Entry[] {
    try {
        const saved: unknown = JSON.parse(storage.getItem(KEY) ?? '[]');

        return Array.isArray(saved) ? saved.filter(isEntry) : [];
    } catch {
        return [];
    }
}

export function createFaces(
    storage: Pick<Storage, 'getItem' | 'setItem'>,
    read: (ids: string[], logins: string[]) => Promise<ChannelFace[]>,
    /** Whether the window is in the tray, where nobody sees a picture. */
    unseen: () => boolean = () => false,
): Faces {
    let known = new Map<string, Entry>();
    // Keys that wait for a question or are in one.
    const open = new Set<string>();
    // When Twitch had no answer for a key.
    const missed = new Map<string, number>();
    let failures = 0;
    let queue: string[] = [];
    let timer: ReturnType<typeof setTimeout> | undefined;
    const listeners = new Set<() => void>();

    const put = (entries: Entry[]) => {
        known = new Map(known);
        for (const entry of entries) {
            known.set(idKey(entry.face.id), entry);
            known.set(loginKey(entry.face.login), entry);
        }
    };
    // The newest entry goes in last, so it wins over one from before a rename.
    put(stored(storage).reverse());

    /** Whether a face is known already, just as it is. */
    const holds = (face: ChannelFace) => {
        const entry = known.get(idKey(face.id));

        return (
            entry !== undefined &&
            within(entry.readAt, STALE_MS) &&
            entry.face.login === face.login &&
            entry.face.display_name === face.display_name &&
            entry.face.profile_image_url === face.profile_image_url
        );
    };

    const remember = (faces: ChannelFace[]) => {
        const fresh = faces.filter((face) => !holds(face));
        if (fresh.length === 0) {
            return;
        }

        put(
            fresh.map(({ id, login, display_name, profile_image_url }) => ({
                face: { id, login, display_name, profile_image_url },
                readAt: Date.now(),
            })),
        );
        const latest = [...new Set(known.values())].sort((a, b) => b.readAt - a.readAt).slice(0, KEPT);
        try {
            storage.setItem(KEY, JSON.stringify(latest));
        } catch {
            // Without storage the pictures are asked for again at the next start.
        }
        listeners.forEach((listener) => listener());
    };

    const plan = (wait: number) => {
        timer ??= setTimeout(() => void send(), wait);
    };

    const send = async () => {
        timer = undefined;
        if (unseen()) {
            plan(UNSEEN_MS);

            return;
        }

        const batch = queue.slice(0, PER_QUESTION);
        queue = queue.slice(PER_QUESTION);
        if (queue.length > 0) {
            plan(GATHER_MS);
        }
        if (batch.length === 0) {
            return;
        }

        const before = failures;
        const named = (kind: string) =>
            batch.filter((key) => key.startsWith(kind)).map((key) => key.slice(kind.length));
        try {
            remember(await read(named('id:'), named('login:')));
            failures = 0;
            for (const key of batch) {
                open.delete(key);
                if (!within(known.get(key)?.readAt ?? 0, STALE_MS)) {
                    missed.set(key, Date.now());
                }
            }
        } catch {
            // `api` logged it. The first letter stands in until then.
            queue = [...batch, ...queue];
            clearTimeout(timer);
            timer = undefined;
            // Several questions of one round fail together and count once.
            failures = before + 1;
            plan(Math.min(RETRY_MS * 2 ** before, LONGEST_RETRY_MS));
        }
    };

    return {
        of: (channel) => lookUp(known, channel)?.face,
        ask: (channels) => {
            let added = false;
            for (const channel of channels) {
                const key = keyOf(channel);
                const entry = lookUp(known, channel);
                const answered =
                    (entry !== undefined && within(entry.readAt, STALE_MS)) || within(missed.get(key) ?? 0, MISSED_MS);
                if (key === '' || answered || open.has(key)) {
                    continue;
                }
                open.add(key);
                queue.push(key);
                added = true;
            }
            if (added) {
                // A new channel does not wait for the next try of an old one.
                clearTimeout(timer);
                timer = undefined;
                plan(GATHER_MS);
            }
        },
        remember,
        subscribe: (listener) => {
            listeners.add(listener);

            return () => {
                listeners.delete(listener);
            };
        },
        snapshot: () => known,
    };
}

let shared: Faces | null = null;

/** The one memory the pages share. */
export function faces(): Faces {
    shared ??= createFaces(
        localStorage,
        async (ids, logins) => (await api.channelFaces(ids, logins)).channels,
        () => !seen(),
    );

    return shared;
}

/** useFaces asks for the channels it does not know and returns a lookup that
 *  answers as soon as Twitch has. */
export function useFaces(channels: ChannelRef[]): (channel: ChannelRef) => ChannelFace | undefined {
    const known = useSyncExternalStore(faces().subscribe, faces().snapshot);
    const wanted = channels.map(({ id = '', login = '' }) => `${id}/${login}`).join('\n');

    useEffect(() => {
        faces().ask(
            wanted.split('\n').map((entry) => {
                const [id, login] = entry.split('/');

                return { id, login };
            }),
        );
    }, [wanted]);

    return useCallback((channel) => lookUp(known, channel)?.face, [known]);
}
