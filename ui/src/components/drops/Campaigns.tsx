import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@ui-sdk/react/select';
import { useState } from 'react';

import CampaignRow, { type MinerFacts } from './CampaignRow';
import { CheckLabel } from '../controls';
import { Icon } from '../icons';
import { Empty, SearchField, textLink } from '../ui';
import { useT } from '../../i18n';
import { pluralKey, type MessageKey } from '../../lang';
import type { CampaignView } from '../../lib/api';
import { searchCampaigns, useDropsView } from '../../lib/dropsView';
import { formatCount } from '../../lib/format';
import {
    filterCampaigns,
    readInventoryToggles,
    saveInventoryToggles,
    type InventoryToggles,
    type StatusFilter,
} from '../../lib/inventoryFilter';

const filters: { value: StatusFilter; label: MessageKey }[] = [
    { value: 'active', label: 'drops.filterActive' },
    { value: 'upcoming', label: 'drops.filterUpcoming' },
    { value: 'finished', label: 'drops.filterFinished' },
    { value: 'unlinked', label: 'drops.filterUnlinked' },
    { value: 'excluded', label: 'drop.skipped' },
    { value: 'ended', label: 'drops.filterEnded' },
    { value: 'all', label: 'drops.filterAll' },
];

/** Every campaign Twitch lists for the account, narrowed by what the person
 *  looks for. The order is Rust's. */
export default function Campaigns({ campaigns, ...miner }: { campaigns: CampaignView[] } & MinerFacts) {
    const t = useT();
    const [status, setStatus] = useState<StatusFilter>('active');
    const [toggles, setToggles] = useState<InventoryToggles>(readInventoryToggles);
    const { query } = useDropsView();
    const visible = filterCampaigns(campaigns, { status, query, ...toggles });

    const toggle = (key: keyof InventoryToggles) => {
        const next = { ...toggles, [key]: !toggles[key] };
        setToggles(next);
        saveInventoryToggles(next);
    };

    return (
        <>
            <div className="mb-5 flex flex-wrap items-center gap-x-5 gap-y-3">
                <div className="w-40">
                    <Select value={status} onValueChange={(value) => setStatus((value as StatusFilter) ?? 'active')}>
                        <SelectTrigger aria-label={t('drops.filter')} className="w-full">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            {filters.map((filter) => (
                                <SelectItem key={filter.value} value={filter.value}>
                                    {t(filter.label)}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>
                <CheckLabel
                    checked={toggles.priorityOnly}
                    onChange={() => toggle('priorityOnly')}
                    label={t('drops.priorityOnly')}
                />
                <CheckLabel
                    checked={toggles.linkedOnly}
                    onChange={() => toggle('linkedOnly')}
                    label={t('drops.linkedOnly')}
                />
                <SearchField
                    value={query}
                    onChange={searchCampaigns}
                    label={t('drops.search')}
                    className="ml-auto w-72"
                />
            </div>

            <div className="mb-2 flex items-center justify-between gap-6 text-ink-faint">
                <p aria-live="polite">
                    {t(pluralKey('drops.shown', visible.length), { count: formatCount(visible.length) })}
                </p>
                <a
                    href="https://www.twitch.tv/drops/campaigns"
                    target="_blank"
                    rel="noreferrer"
                    className={`inline-flex items-center gap-1.5 hover:text-ink ${textLink}`}
                >
                    {t('drops.onTwitch')}
                    <Icon name="externalLink" className="size-3.5" />
                </a>
            </div>
            {visible.length === 0 ? (
                <Empty title={t('drops.none')} hint={t('drops.noneHint')} />
            ) : (
                <ul>
                    {visible.map((campaign) => (
                        <CampaignRow key={campaign.id} campaign={campaign} {...miner} />
                    ))}
                </ul>
            )}
        </>
    );
}
