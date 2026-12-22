import type { ReactNode } from 'react';

import { Spinner } from './ui';
import { useT } from '../i18n';
import { useEvery } from '../lib/clock';
import { STATUS_POLL_MS } from '../lib/live';
import { pollSession, useSession } from '../lib/session';
import SignIn from '../pages/SignIn';

/** Draws the app only while Fall holds a Twitch token it may use. Without one
 *  the sign-in screen is the whole window: no route renders, so no page, bar
 *  or command palette is reachable. A stored token that is still connecting
 *  counts as a session, so a start without network keeps the app. */
export default function SessionGate({ children }: { children: ReactNode }) {
    const session = useSession();
    const t = useT();

    // Twitch can refuse the token while the app runs, so the gate keeps asking.
    useEvery(STATUS_POLL_MS, () => void pollSession());

    if (session.phase === 'loading') {
        return (
            <div className="flex min-h-dvh flex-col items-center justify-center gap-3 px-6 text-ink-faint">
                <Spinner className="size-5" />
                {/* A read that failed says why, and that the next one is on its
                    way, so a window that cannot reach Rust is not a blank wait. */}
                <output className="max-w-sm text-center text-pretty select-text">
                    {session.problem ? (
                        <>
                            <span className="text-danger-ink">{session.problem}</span> {t('common.retrying')}
                        </>
                    ) : (
                        <span className="sr-only">{t('common.loading')}</span>
                    )}
                </output>
            </div>
        );
    }

    if (session.phase === 'signedOut') {
        return <SignIn rejected={session.rejected} />;
    }

    return children;
}
