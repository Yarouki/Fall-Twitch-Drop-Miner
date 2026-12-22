import { Menu, MenuContent, MenuItem, MenuTrigger } from '@ui-sdk/react/menu';

import { Icon } from '../icons';
import { signOutWithQuestion } from '../SignOutDialog';
import { ChannelAvatar, rowMeta } from '../ui';
import { useT } from '../../i18n';
import { stateKey } from '../../lang';
import { useLive } from '../../lib/live';
import { useProfile } from '../../lib/profile';
import { isWatching } from '../../lib/status';
import { openOutside, twitchChannelURL } from '../../lib/twitch';

/** The colour of the small mark on the picture, as a chat shows who is there. */
const presence: Record<string, string> = {
    watching: 'bg-success',
    fetching: 'bg-accent',
    stopped: 'bg-warn',
    error: 'bg-danger',
};

/** Who is signed in, and what the miner does for them. */
export default function Account() {
    const t = useT();
    const status = useLive('status');
    const login = status?.login ?? '';
    const profile = useProfile(login);
    const name = profile?.display_name || login;
    const watching = status !== null && isWatching(status);
    // Between two channels the miner still says that it watches.
    const state = watching ? 'watching' : !status || status.state === 'watching' ? 'fetching' : status.state;

    return (
        <Menu>
            <MenuTrigger
                aria-label={t('account.menu', { name })}
                className="mt-3 flex items-center gap-3 rounded-lg border-t border-line-soft px-3 py-2.5 text-left transition-colors hover:bg-hover data-open:bg-hover"
            >
                <span className="relative">
                    <ChannelAvatar url={profile?.profile_image_url ?? ''} name={name} className="size-9 text-body" />
                    <span
                        className={`absolute -right-0.5 -bottom-0.5 size-3 rounded-full border-2 border-surface transition-colors duration-500 ${presence[state] ?? 'bg-ink-faint'}`}
                    />
                </span>
                <span className="min-w-0 flex-1">
                    <span className="block truncate font-medium">{name}</span>
                    <span className={`block ${rowMeta}`}>{t(stateKey(state))}</span>
                </span>
            </MenuTrigger>
            <MenuContent side="top" align="start" sideOffset={8}>
                <MenuItem onSelect={() => openOutside(twitchChannelURL(login))} disabled={login === ''}>
                    <Icon name="externalLink" />
                    {t('account.openChannel')}
                </MenuItem>
                <MenuItem onSelect={() => void signOutWithQuestion()}>
                    <Icon name="logout" />
                    {t('settings.signOut')}
                </MenuItem>
            </MenuContent>
        </Menu>
    );
}
