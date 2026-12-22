import { motion } from 'motion/react';
import { useEffect, useState } from 'react';

import { Icon } from '../icons';
import { IconAction, Picture } from '../ui';
import { useT } from '../../i18n';
import type { Channel } from '../../lib/api';
import { STILL_MS, streamStill } from '../../lib/twitch';

/** A picture of the stream that is on, renewed as often as Twitch takes one.
 *  Folded away it is not in the page, so it costs neither memory nor traffic. */
export default function StreamStill({
    channel,
    onPlay,
    onFold,
}: {
    channel: Channel;
    onPlay: () => void;
    onFold: () => void;
}) {
    const t = useT();
    const [now, setNow] = useState(() => Date.now());

    useEffect(() => {
        const timer = window.setInterval(() => setNow(Date.now()), STILL_MS);

        return () => window.clearInterval(timer);
    }, []);

    return (
        <motion.div
            initial={{ opacity: 0, width: 0 }}
            animate={{ opacity: 1, width: 'auto' }}
            exit={{ opacity: 0, width: 0 }}
            transition={{ type: 'spring', stiffness: 380, damping: 38 }}
            className="group relative shrink-0 self-start overflow-hidden rounded-xl"
        >
            <button type="button" onClick={onPlay} aria-label={t('stream.watch')} className="relative block">
                <Picture src={streamStill(channel.login, now)} className="h-25 w-44 rounded-xl roomy:h-35 roomy:w-62" />
                <span className="absolute inset-0 grid place-items-center bg-black/45 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
                    <span className="flex items-center gap-2 font-medium text-white">
                        <Icon name="stream" className="size-5" />
                        {t('stream.watch')}
                    </span>
                </span>
            </button>
            <div className="absolute top-1.5 right-1.5 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
                <IconAction
                    icon="x"
                    label={t('stream.hideStill')}
                    hintSide="top"
                    look="size-7 rounded-md bg-black/60 text-white hover:bg-black/80"
                    iconClass="size-3.5"
                    onClick={onFold}
                />
            </div>
        </motion.div>
    );
}
