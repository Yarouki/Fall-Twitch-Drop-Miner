import { AnimatePresence } from 'motion/react';
import { useCallback, useState } from 'react';

import FallingLeaves from '../components/FallingLeaves';
import Channels from '../components/now/Channels';
import Hero from '../components/now/Hero';
import Hints from '../components/now/Hints';
import LastClaims from '../components/now/LastClaims';
import StreamPlayer from '../components/now/StreamPlayer';
import UpNext from '../components/now/UpNext';
import { appName } from '../components/ui';
import { useLive } from '../lib/live';
import { Head } from '../lib/router';
import { awaitingFirstInventory } from '../lib/status';

const STILL_KEY = 'fall.stream.still';

function stillWanted(): boolean {
    try {
        return localStorage.getItem(STILL_KEY) !== 'folded';
    } catch {
        return true;
    }
}

/** The first page: what Fall does now, what comes next, and what it brought. */
export default function Now() {
    const status = useLive('status');
    const points = useLive('points');
    const campaigns = useLive('campaigns');
    const claims = useLive('claims');
    const [still, setStill] = useState(stillWanted);
    const [playing, setPlaying] = useState(false);
    const close = useCallback(() => setPlaying(false), []);

    const keepStill = (open: boolean) => {
        setStill(open);
        try {
            localStorage.setItem(STILL_KEY, open ? 'open' : 'folded');
        } catch {
            // Without storage the choice holds until the window closes.
        }
    };

    // The loader waits for the first answer, so this is only the moment between
    // a sign-out and the sign-in screen.
    if (!status) {
        return null;
    }

    // A pause and an ended broadcast take the channel away. The stream comes
    // back with a press, never by itself.
    if (playing && !status.channel) {
        setPlaying(false);
    }

    const fetching = awaitingFirstInventory(status);

    return (
        <>
            <Head title={appName} />
            <FallingLeaves claimed={status.claimed_total} />

            <Hero
                status={status}
                points={points}
                still={still}
                onStill={keepStill}
                playing={playing}
                onPlay={() => setPlaying(true)}
            />
            <AnimatePresence initial={false}>
                {playing && status.channel ? (
                    <StreamPlayer key="stream" channel={status.channel} onClose={close} />
                ) : null}
            </AnimatePresence>

            <Hints campaigns={campaigns ?? []} mined={status.campaign?.id ?? ''} />

            {/* With nothing to earn the top of the page says so, and two empty
                lists would only say it again. */}
            {fetching || status.queue.length > 0 || status.channels.length > 0 ? (
                <div className="mt-10 grid grid-cols-[minmax(0,1.35fr)_minmax(0,1fr)] gap-x-12">
                    <UpNext status={status} fetching={fetching} />
                    <Channels status={status} fetching={fetching} />
                </div>
            ) : null}

            <div className="mt-12">
                <LastClaims status={status} claims={claims ?? []} />
            </div>
        </>
    );
}
