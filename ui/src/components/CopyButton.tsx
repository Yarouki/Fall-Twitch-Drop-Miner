import { toast } from '@ui-sdk/react/toast';
import { useState } from 'react';

import { ActionButton } from './ui';
import { useT } from '../i18n';

/** How long the button says that the copy landed. */
const SAID_MS = 1500;

/** Copies a block of text and says so on itself. A clipboard that refuses says
 *  it in a toast, so the button never looks dead. */
export function CopyButton({ text, disabled }: { text: string; disabled: boolean }) {
    const t = useT();
    const [copied, setCopied] = useState(false);

    const copy = async () => {
        try {
            await navigator.clipboard.writeText(text);
            setCopied(true);
            window.setTimeout(() => setCopied(false), SAID_MS);
        } catch {
            toast.error(t('common.copyFailed'));
        }
    };

    return (
        <ActionButton
            icon={copied ? 'check' : 'copy'}
            label={copied ? t('common.copied') : t('logs.copy')}
            disabled={disabled}
            onClick={copy}
        />
    );
}
