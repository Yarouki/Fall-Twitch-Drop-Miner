import { motion } from 'motion/react';

import Account from './Account';
import { FallLogo } from '../FallLogo';
import { Icon } from '../icons';
import { appName } from '../ui';
import { useT } from '../../i18n';
import { links, pages, project, type Page } from '../../lib/links';
import { Link, usePage } from '../../lib/router';
import { useNewVersion } from '../../lib/updates';

/** One destination. The mark behind the current one slides from place to
 *  place. */
function NavItem({ page, current }: { page: Page; current: boolean }) {
    const t = useT();

    return (
        <Link
            href={links[page.name]}
            aria-current={current ? 'page' : undefined}
            className={`relative flex h-10 items-center gap-3 rounded-lg px-3 transition-colors ${
                current ? 'font-medium text-ink' : 'text-ink-soft hover:text-ink'
            }`}
        >
            {current ? (
                <motion.span
                    layoutId="nav"
                    transition={{ type: 'spring', stiffness: 520, damping: 40 }}
                    className="absolute inset-0 rounded-lg bg-raised"
                />
            ) : null}
            <Icon
                name={page.icon}
                className={`relative size-4.5 transition-colors ${current ? 'text-accent' : 'text-ink-faint'}`}
            />
            <span className="relative">{t(page.key)}</span>
        </Link>
    );
}

/** A newer version of Fall, as a line that leads to it. */
function NewVersion() {
    const t = useT();
    const { version: running } = usePage<{ version: string }>().props;
    const version = useNewVersion(running);

    if (version === '') {
        return null;
    }

    return (
        <a
            href={project.newest}
            target="_blank"
            rel="noreferrer"
            title={t('update.hint')}
            className="mt-3 flex items-center gap-3 rounded-lg px-3 py-2 text-accent-ink transition-colors hover:bg-hover"
        >
            <Icon name="update" className="size-4.5" />
            {t('update.line', { version })}
        </a>
    );
}

/** The bar on the left: the mark, the search, the pages, and at its foot the
 *  account. */
export default function Sidebar({ onSearch }: { onSearch: () => void }) {
    const t = useT();
    const { url } = usePage();
    const group = (side: Page['side']) =>
        pages
            .filter((page) => page.side === side)
            .map((page) => <NavItem key={page.name} page={page} current={url === links[page.name]} />);

    return (
        <div className="fixed inset-y-0 left-0 z-30 flex w-56 flex-col border-r border-line-soft bg-surface px-3 pt-6 pb-3">
            <Link href={links.now} className="mx-3 mb-6 flex items-center gap-2.5 self-start text-ink">
                <FallLogo className="size-7" />
                <span className="text-lead font-semibold">{appName}</span>
            </Link>

            <button
                type="button"
                onClick={onSearch}
                aria-label={t('command.search')}
                className="mb-4 flex h-9 items-center gap-3 rounded-lg border border-line px-3 text-ink-faint transition-colors hover:bg-hover hover:text-ink"
            >
                <Icon name="search" className="size-4" />
                <span className="flex-1 text-left">{t('command.searchShort')}</span>
                <kbd className="font-sans text-meta">Ctrl K</kbd>
            </button>

            <nav aria-label={t('nav.pages')} className="flex flex-1 flex-col">
                <div className="space-y-0.5">{group('main')}</div>
                <div className="mt-auto space-y-0.5">{group('foot')}</div>
            </nav>

            <NewVersion />
            <Account />
        </div>
    );
}
