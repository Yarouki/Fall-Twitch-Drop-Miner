import { toast } from '@ui-sdk/react/toast';

import { IconAction } from './ui';
import { useT } from '../i18n';
import { api } from '../lib/api';
import { act } from '../lib/live';

/** Runs an action and says so when it failed. */
export async function run(action: () => Promise<unknown>): Promise<void> {
    const failure = await act(action);
    if (failure !== '') {
        toast.error(failure);
    }
}

const sizes = {
    large: { look: 'size-13', icon: 'size-5.5' },
    small: { look: 'size-10', icon: 'size-4.5' },
};

/** The one control for the one decision: Fall mines, or it pauses. A pause
 *  lasts until it is taken back or Fall closes. */
export function PlayButton({ stopped, size = 'large' }: { stopped: boolean; size?: keyof typeof sizes }) {
    const t = useT();
    const { look, icon } = sizes[size];

    return (
        <IconAction
            icon={stopped ? 'play' : 'pause'}
            label={stopped ? t('player.resume') : t('player.pause')}
            hint={stopped ? undefined : t('player.pauseHint')}
            look={`${look} rounded-full bg-accent text-on-accent hover:brightness-110`}
            iconClass={`${icon} fill-current stroke-current ${stopped ? 'translate-x-px' : ''}`}
            onClick={() => run(stopped ? api.start : api.stop)}
        />
    );
}
