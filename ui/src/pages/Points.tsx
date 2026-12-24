import { useState } from 'react';

import { Segments, ToggleRow } from '../components/controls';
import Page from '../components/Page';
import Balances from '../components/points/Balances';
import Bets from '../components/points/Bets';
import IdleChannels from '../components/points/IdleChannels';
import { Notice, SavedMark } from '../components/ui';
import { useT } from '../i18n';
import type { ChannelBalanceView, PointsSettings, PredictionRecord } from '../lib/api';
import { keepChoice, keptChoice } from '../lib/choice';
import { useEvery } from '../lib/clock';
import { useFollowed } from '../lib/followed';
import { usePointsSettings } from '../lib/pointsSettings';
import { router } from '../lib/router';

interface Props {
    channels: ChannelBalanceView[];
    predictions: PredictionRecord[];
    settings: PointsSettings;
}

const VIEWS = ['balances', 'idle', 'bets'] as const;
const VIEW_KEY = 'fall.points.view';

type View = (typeof VIEWS)[number];

/** How often the balances and the bets are read again. */
const RELOAD_MS = 60_000;

/** Everything about channel points in one place: what there is, where more
 *  comes from while no drop runs, and the bets. */
export default function Points({ channels, predictions, settings: initial }: Props) {
    const t = useT();
    const [view, setView] = useState<View>(() => keptChoice(VIEW_KEY, VIEWS));
    const show = (next: View) => {
        setView(next);
        keepChoice(VIEW_KEY, next);
    };
    const { followed, retry } = useFollowed();
    const { settings, apply, failure, saved } = usePointsSettings(initial);
    // A failed read keeps the page as it is, and `api` logged it.
    useEvery(RELOAD_MS, () => void router.reload().catch(() => {}));

    return (
        <Page
            title={t('points.title')}
            aside={
                <div className="flex items-center gap-4">
                    <SavedMark saved={saved} />
                    <Segments
                        value={view}
                        onChange={show}
                        label={t('points.view')}
                        options={[
                            { value: 'balances', label: t('points.balances') },
                            { value: 'idle', label: t('idle.title') },
                            { value: 'bets', label: t('bets.title') },
                        ]}
                    />
                </div>
            }
        >
            {failure ? (
                <div className="mb-6">
                    <Notice tone="error">{failure}</Notice>
                </div>
            ) : null}

            {view === 'balances' ? (
                <div className="space-y-12">
                    <Balances channels={channels} />
                    <ToggleRow
                        checked={settings.claim_chests}
                        onChange={(value) => apply({ claim_chests: value })}
                        label={t('points.claimChests')}
                        hint={t('points.claimChestsHint')}
                    />
                </div>
            ) : view === 'idle' ? (
                <IdleChannels
                    idle={settings.idle_channels}
                    onChange={(idle) =>
                        apply({
                            idle_channels: idle,
                            before_drops: settings.before_drops.filter((login) => idle.includes(login)),
                        })
                    }
                    marked={settings.before_drops}
                    onMark={(marked) => apply({ before_drops: marked })}
                    followed={followed}
                    onRetry={retry}
                />
            ) : (
                <Bets records={predictions} settings={settings} onApply={apply} />
            )}
        </Page>
    );
}
