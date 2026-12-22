import type { ReactNode } from 'react';

import { appName } from './ui';
import { Head } from '../lib/router';

/** A page with its title at the top, and room beside it for what steers the
 *  whole page. */
export default function Page({ title, aside, children }: { title: string; aside?: ReactNode; children: ReactNode }) {
    return (
        <>
            <Head title={`${title}, ${appName}`} />
            <header className="mb-8 flex min-h-9 flex-wrap items-center justify-between gap-x-6 gap-y-3">
                <h1 className="text-title font-semibold">{title}</h1>
                {aside}
            </header>
            {children}
        </>
    );
}
