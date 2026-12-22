import { Segments } from '../components/controls';
import Campaigns from '../components/drops/Campaigns';
import Collection from '../components/drops/Collection';
import Statistics from '../components/drops/Statistics';
import Page from '../components/Page';
import { useT } from '../i18n';
import { setDropsView, useDropsView } from '../lib/dropsView';
import { useLive } from '../lib/live';

/** What can be earned, what was, and how long it took. */
export default function Drops() {
    const t = useT();
    const { view } = useDropsView();
    const campaigns = useLive('campaigns');
    const status = useLive('status');
    const claimed = status?.claimed_total ?? 0;

    return (
        <Page
            title={t('nav.drops')}
            aside={
                <Segments
                    value={view}
                    onChange={setDropsView}
                    label={t('drops.view')}
                    options={[
                        { value: 'campaigns', label: t('drops.campaigns') },
                        { value: 'collection', label: t('drops.collection') },
                        { value: 'statistics', label: t('drops.statistics') },
                    ]}
                />
            }
        >
            {view === 'campaigns' ? (
                <Campaigns
                    campaigns={campaigns ?? []}
                    minedDrop={status?.drop?.id ?? ''}
                    resting={status?.stopped === true || status?.state === 'error'}
                    badges={status?.settings.enable_badges_emotes ?? true}
                />
            ) : view === 'collection' ? (
                <Collection claimed={claimed} />
            ) : (
                <Statistics claimed={claimed} />
            )}
        </Page>
    );
}
