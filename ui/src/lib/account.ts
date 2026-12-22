// What a sign-out tells the reader.

import type { MessageKey } from '../lang';
import type { SignOutResult } from './api';

/** signOutNotice names the warning to show when Twitch did not confirm the revoke. */
export function signOutNotice(result: SignOutResult): MessageKey | null {
    return result.revoked ? null : 'settings.signOutUnconfirmed';
}
