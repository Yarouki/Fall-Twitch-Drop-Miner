import type { ReactNode } from 'react';

import { FallLogo } from '../components/FallLogo';
import { Icon, type IconName } from '../components/icons';
import Page from '../components/Page';
import { ActionButton, Section, textLink } from '../components/ui';
import { useT } from '../i18n';
import type { MessageKey } from '../lang';
import { dropMarks, type DropState } from '../lib/dropState';
import { openIntro } from '../lib/intro';
import { links, pages, project, type PageName } from '../lib/links';
import { Link, usePage } from '../lib/router';

const start: MessageKey[] = ['help.startOrder', 'help.startLink', 'help.startRun'];

const pageWords: Record<Exclude<PageName, 'help'>, MessageKey> = {
    now: 'help.pageNow',
    drops: 'help.pageDrops',
    games: 'help.pageGames',
    points: 'help.pagePoints',
    logs: 'help.pageLogs',
    settings: 'help.pageSettings',
};

/** The states of a reward that wear a mark, in the order a person meets them. */
const states: { state: DropState; words: MessageKey }[] = [
    { state: 'mining', words: 'help.markMining' },
    { state: 'claimed', words: 'help.markClaimed' },
    { state: 'resting', words: 'help.markResting' },
    { state: 'endsSoon', words: 'help.markEndsSoon' },
    { state: 'tooLate', words: 'help.markTooLate' },
    { state: 'unlinked', words: 'help.markUnlinked' },
    { state: 'waits', words: 'help.markWaits' },
    { state: 'gift', words: 'help.markGift' },
    { state: 'skipped', words: 'help.markSkipped' },
    { state: 'badgesOff', words: 'help.markBadgesOff' },
];

const marks: { icon: IconName; name: MessageKey; words: MessageKey }[] = [
    { icon: 'pin', name: 'help.pin', words: 'help.pinHint' },
    { icon: 'beforeDrops', name: 'help.star', words: 'help.starHint' },
    { icon: 'chest', name: 'help.chest', words: 'help.chestHint' },
    { icon: 'streak', name: 'points.streak', words: 'help.streakHint' },
];

const dots: { look: string; words: MessageKey }[] = [
    { look: 'bg-success', words: 'help.dotWorking' },
    { look: 'bg-warn', words: 'help.dotPaused' },
    { look: 'bg-danger', words: 'help.dotProblem' },
];

const choices: { title: MessageKey; words: MessageKey }[] = [
    { title: 'help.first', words: 'help.firstHint' },
    { title: 'help.stream', words: 'help.streamHint' },
    { title: 'help.whichGame', words: 'help.whichGameHint' },
    { title: 'help.whichChannel', words: 'help.whichChannelHint' },
    { title: 'help.nothing', words: 'help.nothingHint' },
    { title: 'help.oneAtATime', words: 'help.oneAtATimeHint' },
];

const problems: { title: MessageKey; words: MessageKey }[] = [
    { title: 'help.stuck', words: 'help.stuckHint' },
    { title: 'help.never', words: 'help.neverHint' },
    { title: 'help.missing', words: 'help.missingHint' },
    { title: 'help.signedOut', words: 'help.signedOutHint' },
    { title: 'help.other', words: 'help.otherHint' },
];

const keys: { keys: string; words: MessageKey }[] = [
    { keys: 'Ctrl K', words: 'help.keySearch' },
    { keys: 'Space', words: 'help.keyMove' },
    { keys: 'Esc', words: 'help.keyClose' },
];

/** What a person needs to know to use Fall, in the order they need it. */
export default function Help() {
    const t = useT();
    const { version } = usePage<{ version: string }>().props;

    return (
        <Page title={t('nav.help')} aside={<ActionButton label={t('help.intro')} onClick={openIntro} />}>
            <div className="space-y-12">
                <Section title={t('help.start')}>
                    <ol>
                        {start.map((words, index) => (
                            <Row key={words} mark={<span className="text-lead font-semibold">{index + 1}</span>}>
                                {t(words)}
                            </Row>
                        ))}
                    </ol>
                </Section>

                <Section title={t('help.pages')}>
                    <ul>
                        {pages.map((page) =>
                            page.name === 'help' ? null : (
                                <Row key={page.name} mark={<Icon name={page.icon} className="size-5 text-accent" />}>
                                    <Link href={links[page.name]} className={`font-medium text-ink ${textLink}`}>
                                        {t(page.key)}
                                    </Link>
                                    <span className="block">{t(pageWords[page.name])}</span>
                                </Row>
                            ),
                        )}
                    </ul>
                </Section>

                <Section title={t('help.marks')}>
                    <ul className="grid grid-cols-1 gap-x-12 roomy:grid-cols-2">
                        {states.map(({ state, words }) => {
                            const { icon, label, look } = dropMarks[state];

                            return (
                                <Row
                                    key={state}
                                    mark={icon ? <Icon name={icon} className={`size-5 ${look}`} /> : null}
                                    title={t(label)}
                                >
                                    {t(words)}
                                </Row>
                            );
                        })}
                        {marks.map(({ icon, name, words }) => (
                            <Row
                                key={icon}
                                mark={<Icon name={icon} className="size-5 text-ink-soft" />}
                                title={t(name)}
                            >
                                {t(words)}
                            </Row>
                        ))}
                        <Row mark={<Icon name="tray" className="size-5 text-ink-soft" />} title={t('help.dots')}>
                            {dots.map(({ look, words }) => (
                                <span key={words} className="flex items-center gap-2">
                                    <span aria-hidden className={`size-2 rounded-full ${look}`} />
                                    {t(words)}
                                </span>
                            ))}
                        </Row>
                    </ul>
                </Section>

                <Section title={t('help.choices')}>
                    <Answers entries={choices} />
                </Section>

                <Section title={t('help.problems')}>
                    <Answers entries={problems} />
                </Section>

                <Section title={t('help.keys')}>
                    <ul>
                        {keys.map((entry) => (
                            <li key={entry.keys} className="flex items-center gap-5 border-t border-line-soft py-3">
                                <kbd className="w-20 shrink-0 rounded-md bg-raised px-2 py-1 text-center font-sans text-meta">
                                    {entry.keys}
                                </kbd>
                                <span className="text-ink-soft">{t(entry.words)}</span>
                            </li>
                        ))}
                    </ul>
                </Section>

                <div className="flex items-center gap-5 border-t border-line-soft pt-6">
                    <FallLogo className="size-10 text-accent" />
                    <p className="min-w-0 flex-1 text-pretty text-ink-soft">{t('help.about', { version })}</p>
                    <Outside icon="source" href={project.source}>
                        {t('help.source')}
                    </Outside>
                    <Outside icon="alert" href={project.issues}>
                        {t('help.report')}
                    </Outside>
                    <Outside icon="license" href={project.license}>
                        {t('help.license')}
                    </Outside>
                </div>
            </div>
        </Page>
    );
}

/** One line of the page: a mark, and what it is about. */
function Row({ mark, title, children }: { mark: ReactNode; title?: string; children: ReactNode }) {
    return (
        <li className="flex items-start gap-4 border-t border-line-soft py-3.5">
            <span aria-hidden className="grid h-6 w-6 shrink-0 place-items-center text-accent">
                {mark}
            </span>
            <div className="max-w-prose min-w-0 text-pretty text-ink-soft">
                {title ? <p className="font-medium text-ink">{title}</p> : null}
                {children}
            </div>
        </li>
    );
}

function Answers({ entries }: { entries: { title: MessageKey; words: MessageKey }[] }) {
    const t = useT();

    return (
        <dl>
            {entries.map(({ title, words }) => (
                <div
                    key={title}
                    className="grid grid-cols-[14rem_minmax(0,1fr)] gap-8 border-t border-line-soft py-3.5"
                >
                    <dt className="font-medium">{t(title)}</dt>
                    <dd className="max-w-prose text-pretty text-ink-soft">{t(words)}</dd>
                </div>
            ))}
        </dl>
    );
}

function Outside({ icon, href, children }: { icon: IconName; href: string; children: ReactNode }) {
    return (
        <a
            href={href}
            target="_blank"
            rel="noreferrer"
            className={`flex shrink-0 items-center gap-2 font-medium ${textLink}`}
        >
            <Icon name={icon} />
            {children}
        </a>
    );
}
