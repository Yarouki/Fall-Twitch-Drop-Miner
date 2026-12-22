import { textLink } from './ui';
import { useT } from '../i18n';
import { twitchGameLink } from '../lib/twitch';

/** The name of a game as the link to its page on Twitch. A name whose slug is
 *  not known yet opens Twitch's search for it. */
export function GameLink({ name, slug, className = '' }: { name: string; slug: string; className?: string }) {
    const t = useT();
    const href = twitchGameLink(slug, name);

    if (href === null) {
        return <span className={className}>{name}</span>;
    }

    return (
        <a
            href={href}
            target="_blank"
            rel="noreferrer"
            title={t('common.openGame', { name })}
            className={`${textLink} ${className}`}
        >
            {name}
        </a>
    );
}
