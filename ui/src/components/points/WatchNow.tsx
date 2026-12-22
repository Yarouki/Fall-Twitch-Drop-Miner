import { run } from '../PlayButton';
import { Equalizer, IconAction, rowIconLook } from '../ui';
import { useT } from '../../i18n';
import { api } from '../../lib/api';
import { focusRow } from '../../lib/focus';
import { useLive } from '../../lib/live';
import { collectsPointsOn, isWatching } from '../../lib/status';

/** Starts the stream of a channel for its points. The one that is on wears the
 *  moving bars instead, and an offline one keeps the place empty. */
export default function WatchNow({ login, name, live }: { login: string; name: string; live: boolean }) {
    const t = useT();
    const status = useLive('status');

    return (
        <span className="grid size-8 shrink-0 place-items-center">
            {status && collectsPointsOn(status, login) ? (
                <Equalizer moving={isWatching(status)} />
            ) : live ? (
                <IconAction
                    icon="play"
                    label={t('idle.watch', { name })}
                    hint={t('idle.watchHint')}
                    look={rowIconLook}
                    iconClass="size-4"
                    onClick={(event) => {
                        // The bars take the place of the button.
                        focusRow(event.currentTarget);

                        return run(() => api.watchForPoints(login));
                    }}
                />
            ) : null}
        </span>
    );
}
