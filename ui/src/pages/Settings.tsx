import { useRef, useState } from 'react';

import { SettingRow, Segments, ToggleRow } from '../components/controls';
import Page from '../components/Page';
import { signOutWithQuestion } from '../components/SignOutDialog';
import { ActionButton, ChannelAvatar, Notice, SavedMark, Section } from '../components/ui';
import { useT } from '../i18n';
import type { MessageKey } from '../lang';
import { api, type PointsSettings, type Settings as SettingsValue, type SignInInfo } from '../lib/api';
import { stamp } from '../lib/format';
import { setMotion, useMotion } from '../lib/motion';
import { usePointsSettings } from '../lib/pointsSettings';
import { useProfile } from '../lib/profile';
import { usePage } from '../lib/router';
import { useSavedMark } from '../lib/saved';
import { updates, useUpdateSwitch } from '../lib/updates';

interface Props {
    settings: SettingsValue;
    points: PointsSettings;
    login: string;
    signIn: SignInInfo;
    autostart: boolean;
}

type Mode = SettingsValue['priority_mode'];

const modes: { value: Mode; label: MessageKey; hint: MessageKey }[] = [
    { value: 'low_availability', label: 'mode.tightest', hint: 'mode.tightestHint' },
    { value: 'ending_soonest', label: 'mode.soonest', hint: 'mode.soonestHint' },
];

/** What is set once and then left alone. Every change saves by itself. */
export default function Settings({
    settings: initial,
    points: initialPoints,
    login,
    signIn,
    autostart: startsWithWindows,
}: Props) {
    const t = useT();
    const { version } = usePage<{ version: string }>().props;
    const profile = useProfile(login);
    const moving = useMotion();
    const asking = useUpdateSwitch();
    const [settings, setSettings] = useState(initial);
    const [autostart, setAutostart] = useState(startsWithWindows);
    const [failure, setFailure] = useState('');
    const points = usePointsSettings(initialPoints);
    const { saved, markSaved } = useSavedMark();
    // Each save takes a number, and only the newest answer is drawn.
    const saves = useRef(0);

    const reason = (problem: unknown) =>
        problem instanceof Error && problem.message !== '' ? problem.message : t('common.saveFailed');

    const apply = async (patch: Partial<SettingsValue>) => {
        const mine = ++saves.current;
        const show = (stored: SettingsValue) => {
            if (mine === saves.current) {
                setSettings(stored);
            }
        };
        setSettings({ ...settings, ...patch });
        setFailure('');

        try {
            show(await api.updateSettings(patch));
            markSaved();
        } catch (problem) {
            setFailure(reason(problem));
            // The control already moved. Put back what Rust still holds.
            await api
                .settings()
                .then(show)
                .catch(() => {});
        }
    };

    // The registry is the only record of the choice, so the switch draws its
    // answer and not the press.
    const changeAutostart = async (next: boolean) => {
        setFailure('');
        setAutostart(next);

        try {
            setAutostart(await api.setAutostart(next));
            markSaved();
        } catch (problem) {
            setFailure(reason(problem));
            setAutostart(await api.autostart().catch(() => !next));
        }
    };

    const mode = modes.find((entry) => entry.value === settings.priority_mode) ?? modes[0];

    return (
        <Page title={t('nav.settings')} aside={<SavedMark saved={saved || points.saved} />}>
            <div className="space-y-12">
                {failure ? <Notice tone="error">{failure}</Notice> : null}

                <Section title={t('settings.mining')}>
                    <SettingRow label={t('mode.title')} hint={t(mode.hint)}>
                        <Segments
                            value={mode.value}
                            onChange={(value) => void apply({ priority_mode: value })}
                            label={t('mode.title')}
                            options={modes.map((entry) => ({ value: entry.value, label: t(entry.label) }))}
                        />
                    </SettingRow>
                    <ToggleRow
                        checked={settings.priority_only}
                        onChange={(value) => void apply({ priority_only: value })}
                        label={t('settings.priorityOnly')}
                        hint={t('settings.priorityOnlyHint')}
                    />
                    <ToggleRow
                        checked={settings.enable_badges_emotes}
                        onChange={(value) => void apply({ enable_badges_emotes: value })}
                        label={t('settings.badges')}
                        hint={t('settings.badgesHint')}
                    />
                </Section>

                <Section title={t('points.title')}>
                    {points.failure ? <Notice tone="error">{points.failure}</Notice> : null}
                    <ToggleRow
                        checked={points.settings.drops_while_offline}
                        onChange={(value) => points.apply({ drops_while_offline: value })}
                        label={t('settings.fillGaps')}
                        hint={t('settings.fillGapsHint')}
                    />
                </Section>

                <Section title={t('settings.app')}>
                    <ToggleRow
                        checked={autostart}
                        onChange={(value) => void changeAutostart(value)}
                        label={t('settings.autostart')}
                        hint={t('settings.autostartHint')}
                    />
                    <ToggleRow
                        checked={moving}
                        onChange={setMotion}
                        label={t('settings.motion')}
                        hint={t('settings.motionHint')}
                    />
                    <ToggleRow
                        checked={asking}
                        onChange={(value) => updates().turn(value)}
                        label={t('settings.updates')}
                        hint={t('settings.updatesHint')}
                    />
                </Section>

                <Section title={t('settings.account')}>
                    <div className="flex items-center gap-4 border-t border-line-soft py-5">
                        <ChannelAvatar
                            url={profile?.profile_image_url ?? ''}
                            name={profile?.display_name || login}
                            className="size-14 text-title"
                        />
                        <div className="min-w-0 flex-1">
                            <p className="truncate text-lead font-semibold">
                                {profile?.display_name || login || t('settings.notConnected')}
                            </p>
                            <p className="text-ink-faint">
                                {signIn.updated_at
                                    ? t('settings.signedInSince', { time: stamp(signIn.updated_at) })
                                    : t('settings.notConnected')}
                            </p>
                        </div>
                        <ActionButton
                            variant="danger"
                            icon="logout"
                            label={t('settings.signOut')}
                            onClick={() => void signOutWithQuestion()}
                        />
                    </div>
                </Section>

                {version ? <p className="text-meta text-ink-faint">{t('settings.version', { version })}</p> : null}
            </div>
        </Page>
    );
}
