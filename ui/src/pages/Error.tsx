import Page from '../components/Page';
import { ActionButton } from '../components/ui';
import { useT } from '../i18n';
import { links } from '../lib/links';
import { router, type ErrorProps } from '../lib/router';

/** A page that could not open says why, and offers the way on. */
export default function Error({ error }: ErrorProps) {
    const t = useT();
    const lost = error.status === 404;

    return (
        <Page title={t('error.title')}>
            <p className="max-w-prose text-lead text-pretty text-ink-soft select-text">{error.message}</p>
            <ActionButton
                className="mt-6"
                icon={lost ? 'now' : 'refresh'}
                label={lost ? t('error.home') : t('common.tryAgain')}
                onClick={() => (lost ? router.visit(links.now) : router.reload())}
            />
        </Page>
    );
}
