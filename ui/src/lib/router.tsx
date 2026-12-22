// A small router. It offers the five things the pages import (Link, Head,
// router.visit, router.reload, usePage) on top of a route table whose loaders
// call Rust through `invoke`, so a page receives its data as props.
//
// The address lives in the hash: Tauri serves the bundle from its own protocol
// with no server fallback, so a reload at /inventory would find no file.

import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useSyncExternalStore, type ComponentProps, type ComponentType, type MouseEvent } from 'react';

import { translate } from '../lang';

type Props = object;

/** What the error page receives: a status and a sentence. */
export type ErrorProps = { error: { status: number; message: string } };

/** One page: the name it is keyed by, what draws it, and what fetches its props. */
export type Route = {
    name: string;
    // Each page declares its own props, and its loader returns exactly those.
    // oxlint-disable-next-line typescript/no-explicit-any
    component: ComponentType<any>;
    load: () => Promise<Props>;
};

type Page = {
    url: string;
    name: string;
    // oxlint-disable-next-line typescript/no-explicit-any
    component: ComponentType<any>;
    props: Props;
};

let routes: Record<string, Route> = {};
let errorPage: ComponentType<ErrorProps> = () => null;
let shared: Record<string, unknown> = {};
let page: Page | null = null;
// Each visit takes a number, and only the newest may publish, so a slow loader
// that answers late cannot replace the page the reader moved on to.
let visits = 0;
let listening = false;
const listeners = new Set<() => void>();

const publish = () => listeners.forEach((listener) => listener());

function errorProps(status: number, message: string): ErrorProps {
    return { error: { status, message } };
}

/** The message a failed loader carries. A Rust error arrives wrapped by
 *  `lib/api.ts`, so its sentence is the message. */
function reason(problem: unknown): string {
    return problem instanceof Error && problem.message !== '' ? problem.message : translate('error.loadFailed');
}

async function resolve(url: string): Promise<Page> {
    const route = routes[url];
    if (!route) {
        return { url, name: 'Error', component: errorPage, props: errorProps(404, translate('error.notFound')) };
    }

    try {
        return { url, name: route.name, component: route.component, props: await route.load() };
    } catch (problem) {
        console.error(`loading ${url} failed`, problem);

        return { url, name: 'Error', component: errorPage, props: errorProps(500, reason(problem)) };
    }
}

function show(next: Page, { scroll, replace }: { scroll: boolean; replace: boolean }) {
    page = next;
    if (window.location.hash !== `#${next.url}`) {
        if (replace) {
            window.history.replaceState(null, '', `#${next.url}`);
        } else {
            window.history.pushState(null, '', `#${next.url}`);
        }
    }
    if (scroll) {
        window.scrollTo(0, 0);
    }
    publish();
}

async function go(url: string, options: { scroll: boolean; replace: boolean }): Promise<void> {
    const visit = ++visits;
    const next = await resolve(url);
    if (visit === visits) {
        show(next, options);
    }
}

/** Loads the current page's props again. A reload never takes a visit number:
 *  a page the reader asked for meanwhile wins, and a reload that lands after
 *  it is dropped. A failed loader keeps the page on screen and rejects, so the
 *  page that asked can say what went wrong. */
async function reload(): Promise<void> {
    const current = page;
    const route = current ? routes[current.url] : undefined;
    if (!current || !route) {
        return go(current?.url ?? currentPath(), { scroll: false, replace: true });
    }

    // The error page stands in for a page that did not open, so trying again
    // opens that page and does not feed its props to the error page.
    if (current.name !== route.name) {
        return go(current.url, { scroll: false, replace: true });
    }

    const visit = visits;
    const props = await route.load();
    if (visit === visits && page === current) {
        show({ ...current, props }, { scroll: false, replace: true });
    }
}

function currentPath(): string {
    return window.location.hash.slice(1) || '/';
}

export const router = {
    /** Opens a page by its path and scrolls to the top. */
    visit: (url: string) => go(url, { scroll: true, replace: false }),
    /** Loads the current page's props again; the mounted page keeps its state. */
    reload,
};

/** boot installs the route table and loads the page the address names. */
export async function boot(
    table: Record<string, Route>,
    options: { shared: Record<string, unknown>; error: ComponentType<ErrorProps> },
): Promise<void> {
    routes = table;
    shared = options.shared;
    errorPage = options.error;
    page = null;
    if (!listening) {
        listening = true;
        window.addEventListener('popstate', () => void go(currentPath(), { scroll: true, replace: true }));
    }
    // The first page replaces the bare address, so Back does not land on it.
    await go(currentPath(), { scroll: false, replace: true });
}

function subscribe(listener: () => void) {
    listeners.add(listener);

    return () => {
        listeners.delete(listener);
    };
}

const snapshot = () => page;

/** usePage returns the current path and the shared props merged under the page
 *  props. */
export function usePage<T = Record<string, unknown>>(): { url: string; props: T } {
    const current = useSyncExternalStore(subscribe, snapshot);

    return { url: current?.url ?? '/', props: { ...shared, ...current?.props } as T };
}

/** App draws the current page. It is keyed by the page's name, so a visit to the
 *  same page swaps its props and keeps its state. */
export function App() {
    const current = useSyncExternalStore(subscribe, snapshot);
    if (!current) {
        return null;
    }

    const Component = current.component;

    return <Component key={current.name} {...current.props} />;
}

/** Link opens a page without a reload. Fall has one window, so a click with a
 *  modifier opens the page in it as well. */
export function Link({ href, onClick, children, ...rest }: ComponentProps<'a'> & { href: string }) {
    const follow = (event: MouseEvent<HTMLAnchorElement>) => {
        onClick?.(event);
        if (event.defaultPrevented || event.button !== 0) {
            return;
        }

        event.preventDefault();
        void router.visit(href);
    };

    return (
        <a href={`#${href}`} onClick={follow} {...rest}>
            {children}
        </a>
    );
}

/** Head names the page in the document and in the window's title bar. */
export function Head({ title }: { title: string }) {
    useEffect(() => {
        document.title = title;
        try {
            getCurrentWindow()
                .setTitle(title)
                .catch((problem: unknown) => console.warn('the window title was not set', problem));
        } catch (problem) {
            // Outside a Tauri window (a plain browser) there is no window to name.
            console.warn('the window title was not set', problem);
        }
    }, [title]);

    return null;
}
