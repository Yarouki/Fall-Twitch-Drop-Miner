import './css/app.css';
import '@fontsource/instrument-sans/latin-400.css';
import '@fontsource/instrument-sans/latin-500.css';
import '@fontsource/instrument-sans/latin-600.css';
import '@fontsource/jetbrains-mono/latin-400.css';
import { getVersion } from '@tauri-apps/api/app';
import { OverlayHost } from '@ui-sdk/react/overlays';
import { MotionConfig } from 'motion/react';
import { Component, StrictMode, type ErrorInfo, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';

import SessionGate from './components/SessionGate';
import Shell from './components/shell/Shell';
import SignOutDialog from './components/SignOutDialog';
import { ActionButton } from './components/ui';
import { useT } from './i18n';
import { applyMotion, useMotion } from './lib/motion';
import { keepOneBeat } from './lib/beat';
import { behaveLikeAProgram } from './lib/program';
import { App, boot } from './lib/router';
import { followSight } from './lib/seen';
import { refreshSession } from './lib/session';
import ErrorPage from './pages/Error';
import { routes } from './routes';

/** A render that throws would leave a blank window with no way back. The
 * boundary keeps the shell and offers the one action that helps. */
class Boundary extends Component<{ children: ReactNode }, { failed: boolean }> {
    state = { failed: false };

    static getDerivedStateFromError() {
        return { failed: true };
    }

    componentDidCatch(error: Error, info: ErrorInfo) {
        // The devtools console is where a bug report starts; the page stays readable.
        console.error('page failed to render', error, info.componentStack);
    }

    render() {
        return this.state.failed ? <Crashed /> : this.props.children;
    }
}

function Crashed() {
    const t = useT();

    return (
        <main className="grid min-h-dvh place-items-center px-6 text-center">
            <div className="max-w-sm">
                <p className="text-lead text-pretty text-ink-soft">{t('common.crashed')}</p>
                <ActionButton
                    className="mt-5"
                    icon="refresh"
                    label={t('common.reload')}
                    onClick={() => window.location.reload()}
                />
            </div>
        </main>
    );
}

/** The version Tauri reports for this build. The settings print it, so a
 *  failure to read it is a missing line, not a reason to stop the app. */
async function version(): Promise<string> {
    try {
        return await getVersion();
    } catch (problem) {
        console.error('reading the app version failed', problem);

        return '';
    }
}

/** Motion asks Windows by default. Fall has its own switch. */
function Moving({ children }: { children: ReactNode }) {
    return <MotionConfig reducedMotion={useMotion() ? 'never' : 'always'}>{children}</MotionConfig>;
}

async function start() {
    applyMotion();
    behaveLikeAProgram();
    void followSight();
    keepOneBeat();

    const element = document.getElementById('app');
    if (!element) {
        throw new Error('index.html has no #app element');
    }

    // The session comes first: Rust answers once its boot has read the stored
    // token, so the first frame is already the right screen, and the page the
    // router loads next reads a status that knows about that token.
    const [, shared] = await Promise.all([refreshSession(), version()]);
    await boot(routes, { shared: { version: shared }, error: ErrorPage });

    createRoot(element).render(
        // Development only: React runs each render and effect twice, so a
        // missing cleanup shows up here rather than in a bug report.
        <StrictMode>
            <Boundary>
                <Moving>
                    <SessionGate>
                        <Shell>
                            <App />
                        </Shell>
                    </SessionGate>
                </Moving>
                <SignOutDialog />
                <OverlayHost />
            </Boundary>
        </StrictMode>,
    );
}

void start();
