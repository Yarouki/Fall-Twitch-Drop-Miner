import { getCurrentWindow } from '@tauri-apps/api/window';
import { motion, useIsPresent } from 'motion/react';
import { useEffect, useRef, useState } from 'react';

import { IconAction } from '../ui';
import { useT } from '../../i18n';
import type { Channel } from '../../lib/api';
import { keepPolling } from '../../lib/seen';
import { streamEmbeds } from '../../lib/twitch';

const CHAT_KEY = 'fall.stream.chat';

/** What the two Twitch pages may do. Not on the list, and so refused by the
 *  browser: turning the window to another address, opening windows, and
 *  downloads. Their origin is their own, so `allow-same-origin` gives them
 *  nothing of Fall's. */
const SANDBOX = 'allow-scripts allow-same-origin';

function chatWanted(): boolean {
    try {
        return localStorage.getItem(CHAT_KEY) !== 'off';
    } catch {
        return true;
    }
}

/** The stream itself, with its chat. It exists only from the press on "Play
 *  the stream" until it is closed, the page is left or the window goes to the tray,
 *  so it never plays in the tray. It follows the miner to the next channel, behind
 *  another window too. */
export default function StreamPlayer({ channel, onClose }: { channel: Channel; onClose: () => void }) {
    const t = useT();
    const [chat, setChat] = useState(chatWanted);
    // The section folds away in its own time, and in the tray that time stands
    // still. The stream itself ends with the press.
    const present = useIsPresent();
    const box = useRef<HTMLElement>(null);
    const embeds = streamEmbeds(channel.login, window.location.hostname);

    // The button that opened the stream is gone, so the keyboard goes along.
    useEffect(() => box.current?.focus({ preventScroll: true }), []);

    useEffect(keepPolling, []);

    // Closing the window hides it, and a hidden page would go on playing.
    useEffect(() => {
        const stop = getCurrentWindow()
            .listen('tauri://close-requested', onClose)
            .catch((problem: unknown) => {
                console.warn('the player cannot tell when the window closes', problem);

                return () => {};
            });

        return () => void stop.then((off) => off());
    }, [onClose]);

    const toggleChat = () => {
        const next = !chat;
        setChat(next);
        try {
            localStorage.setItem(CHAT_KEY, next ? 'on' : 'off');
        } catch {
            // Without storage the choice holds until the window closes.
        }
    };

    return (
        <motion.section
            ref={box}
            tabIndex={-1}
            aria-label={t('stream.title', { name: channel.display_name })}
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ type: 'spring', stiffness: 260, damping: 34 }}
            className="overflow-hidden"
        >
            <div className="pt-10">
                <div className="flex items-center justify-between pb-3">
                    <h2 className="text-lead font-semibold">{t('stream.title', { name: channel.display_name })}</h2>
                    <div className="flex">
                        <IconAction
                            icon="chat"
                            label={chat ? t('stream.hideChat') : t('stream.showChat')}
                            onClick={toggleChat}
                        />
                        <IconAction icon="x" label={t('stream.close')} onClick={onClose} />
                    </div>
                </div>
                <div className="flex h-[min(27rem,62vh)] gap-3">
                    {present ? (
                        <iframe
                            key={embeds.player}
                            src={embeds.player}
                            title={t('stream.title', { name: channel.display_name })}
                            sandbox={SANDBOX}
                            allow="autoplay; fullscreen"
                            className="h-full min-w-0 flex-1 rounded-xl border-0 bg-black"
                        />
                    ) : null}
                    {present && chat ? (
                        <iframe
                            key={embeds.chat}
                            src={embeds.chat}
                            title={t('stream.chat')}
                            sandbox={SANDBOX}
                            className="h-full w-76 shrink-0 rounded-xl border-0 bg-black"
                        />
                    ) : null}
                </div>
                <p className="mt-2 text-ink-faint">{t('stream.note')}</p>
            </div>
        </motion.section>
    );
}
