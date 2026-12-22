import { toast } from '@ui-sdk/react/toast';
import { motion } from 'motion/react';
import { useState } from 'react';

import { FallLogo } from '../components/FallLogo';
import { ActionButton, Notice, appName } from '../components/ui';
import { useT } from '../i18n';
import { useMotion } from '../lib/motion';
import { Head } from '../lib/router';
import { signInWithTwitch } from '../lib/session';

interface Props {
    /** Twitch refused the stored token, so this is a sign-in again. */
    rejected: boolean;
}

/** The whole window while Fall has no working Twitch session: the mark, what
 *  signing in does, and the one action that gets past it. */
export default function SignIn({ rejected }: Props) {
    const t = useT();
    const moving = useMotion();
    const [failure, setFailure] = useState('');

    // The button stays pending until the command settles, which is as long as
    // the Twitch window is open, so the press itself is the waiting state.
    const start = async () => {
        setFailure('');

        try {
            const login = await signInWithTwitch();
            toast.success(t('signIn.done', { login }));
        } catch (problem) {
            setFailure(problem instanceof Error && problem.message !== '' ? problem.message : t('signIn.failed'));
        }
    };

    return (
        <main className="relative grid min-h-dvh place-items-center overflow-hidden px-8">
            <Head title={appName} />
            <span
                aria-hidden
                className="absolute top-1/2 left-1/2 size-[46rem] -translate-1/2 rounded-full bg-accent-deep/30 blur-3xl"
            />
            <div aria-hidden className="grain absolute inset-0" />
            <div className="relative flex max-w-3xl items-center gap-16">
                <motion.span
                    className="origin-top text-accent"
                    animate={moving ? { rotate: [-4, 5, -4] } : undefined}
                    transition={{ duration: 7, repeat: Infinity, ease: 'easeInOut' }}
                >
                    <FallLogo className="size-56" />
                </motion.span>
                <div className="max-w-sm">
                    <h1 className="text-display font-semibold">{appName}</h1>
                    <p className="mt-3 text-lead text-pretty text-ink-soft">{t('signIn.lead')}</p>
                    <div className="mt-6 space-y-3">
                        {rejected ? <Notice tone="warning">{t('signIn.rejected')}</Notice> : null}
                        {failure ? <Notice tone="error">{failure}</Notice> : null}
                    </div>
                    <ActionButton
                        variant="primary"
                        icon="login"
                        label={t('signIn.button')}
                        busyLabel={t('signIn.waiting')}
                        onClick={() => start()}
                        className="mt-4 h-11! px-5!"
                    />
                    <p className="mt-4 text-pretty text-ink-faint">{t('signIn.hint')}</p>
                </div>
            </div>
        </main>
    );
}
