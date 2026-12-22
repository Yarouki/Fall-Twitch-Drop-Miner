// The one place the stream's address is built. Twitch serves a channel at its
// login, which the API returns beside the display name.

/** The live page of a channel, by its login rather than its display name. */
export function twitchChannelURL(login: string): string {
    return `https://www.twitch.tv/${encodeURIComponent(login)}`;
}

/** The directory of a game, by its slug. A channel names the game it plays, and
 *  the slug is how Twitch addresses that game's own page. */
export function twitchGameURL(slug: string): string {
    return `https://www.twitch.tv/directory/category/${encodeURIComponent(slug)}`;
}

/** Twitch's search for a game whose slug is not known yet, such as a name typed
 *  into the priority list before any campaign of it arrived. */
export function twitchGameSearchURL(name: string): string {
    return `https://www.twitch.tv/search?term=${encodeURIComponent(name)}`;
}

/** The Twitch address for a game name: its directory page when the slug is
 *  known, otherwise the search for its name. Null means there is nothing to
 *  open, so the name stays plain text. */
export function twitchGameLink(slug: string, name: string): string | null {
    const cleanSlug = slug.trim();
    if (cleanSlug !== '') {
        return twitchGameURL(cleanSlug);
    }

    const cleanName = name.trim();
    if (cleanName !== '') {
        return twitchGameSearchURL(cleanName);
    }

    return null;
}

/** An address Twitch sent, kept only when it is `https:`, so a link the page
 *  draws can never run a script or open a file. Null means: draw it as text. */
export function httpsLink(address: string): string | null {
    const trimmed = address.trim();
    try {
        return new URL(trimmed).protocol === 'https:' ? trimmed : null;
    } catch {
        return null;
    }
}

/** Opens an address in the default browser. The window refuses every page of
 *  its own and hands `https:` addresses on (src-tauri/src/window.rs). */
export function openOutside(address: string): void {
    window.open(address, '_blank', 'noreferrer');
}

/** How often Twitch renews the still of a stream. */
export const STILL_MS = 5 * 60 * 1000;

/** The still picture of a live stream. `at` changes the address once per
 *  renewal, so the browser asks for the new one and not for each poll. */
export function streamStill(login: string, at: number): string {
    const name = encodeURIComponent(login.toLowerCase());

    return `https://static-cdn.jtvnw.net/previews-ttv/live_user_${name}-440x248.jpg?at=${Math.floor(at / STILL_MS)}`;
}

/** Twitch's player and chat for a page of its own, on the host of this window.
 *  Fall's sign-in lives in a window that shares no cookies with this one, so
 *  the player is a stranger to Twitch: it cannot count as a second stream of
 *  the account, which would disturb the drop. */
export function streamEmbeds(login: string, host: string): { player: string; chat: string } {
    const player = new URL('https://player.twitch.tv/');
    player.search = new URLSearchParams({ channel: login, parent: host, muted: 'true', autoplay: 'true' }).toString();
    const chat = new URL(`https://www.twitch.tv/embed/${encodeURIComponent(login)}/chat`);
    chat.search = `${new URLSearchParams({ parent: host }).toString()}&darkpopout`;

    return { player: player.href, chat: chat.href };
}

/** The same profile picture at 300 pixels. Twitch writes the size into the
 *  address; one without a size stays as it is. */
export function largePicture(url: string): string {
    return url.replace(/-70x70(?=\.[a-z]+$)/, '-300x300');
}
