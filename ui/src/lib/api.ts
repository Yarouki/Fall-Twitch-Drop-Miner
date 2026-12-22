// Typed access to the Rust side. Every call is one Tauri command. Field names
// are exactly what Rust serializes (snake_case).

import { Channel as IpcChannel, invoke } from '@tauri-apps/api/core';

export interface Game {
    id: string;
    name: string;
    slug: string;
    box_art_url: string;
}

export interface Benefit {
    id: string;
    name: string;
    type: string;
    image_url: string;
}

export interface Drop {
    id: string;
    name: string;
    campaign_id: string;
    game: string;
    starts_at: string;
    ends_at: string;
    required_minutes: number;
    current_minutes: number;
    claimed: boolean;
    benefits: Benefit[];
    /** The drops that have to be done before this one counts. */
    precondition_ids: string[];
}

export interface Channel {
    id: string;
    login: string;
    display_name: string;
    game: Game;
    viewers: number;
    online: boolean;
    acl: boolean;
}

/** The game a tracked channel carries: the name its row prints and the slug its
 *  hint links to. */
export interface ChannelGame {
    name: string;
    slug: string;
}

export interface ChannelView extends Omit<Channel, 'game'> {
    game: ChannelGame;
    /** At most one tracked channel is watched, and it is `Status.channel`. */
    watching: boolean;
}

export interface Campaign {
    id: string;
    name: string;
    game: Game;
    status: string;
    starts_at: string;
    ends_at: string;
    linked: boolean;
    link_url: string;
    /** What the organiser wrote about the campaign, or "". Twitch has no text
     *  for a single reward. */
    description: string;
    /** The organiser's page about it, or "". */
    details_url: string;
    has_badge_or_emote: boolean;
    allow_channels: Channel[];
    /** Rust's answer to one question: do the minutes this campaign has left
     *  still fit before the windows of its drops close? A page reads it and
     *  never works it out again. */
    finishable: boolean;
    drops: Drop[];
}

export interface CampaignView extends Omit<Campaign, 'allow_channels' | 'description' | 'details_url'> {
    /** The allow list as names: the card prints one truncated line, and a
     *  campaign can name hundreds of channels. */
    allowed_channels: string[];
    claimed_drops: number;
    total_drops: number;
    remaining_minutes: number;
    progress: number;
    active: boolean;
    upcoming: boolean;
    excluded: boolean;
    /** The game is on the priority list, matched as Rust's ranking matches it. */
    priority: boolean;
    active_drop: Drop | null;
    next_drop: Drop | null;
}

export interface GameView extends Game {
    priority: boolean;
    excluded: boolean;
}

export interface Settings {
    priority_mode: 'ending_soonest' | 'low_availability';
    /** Mine only the games in the priority list. A scope, not a ranking. */
    priority_only: boolean;
    priority: string[];
    exclude: string[];
    enable_badges_emotes: boolean;
}

/** One game of the ranking, in the order the miner works through them, with the
 *  campaign that comes next for it. The order is Rust's: the page draws the
 *  list as it arrives and never sorts it. */
export interface QueueEntry {
    id: string;
    name: string;
    game: string;
    game_slug: string;
    box_art_url: string;
    /** How many campaigns of the ranking the game has, this one included. */
    campaigns: number;
    ends_at: string;
    remaining_minutes: number;
    /** The campaign's tightest slack as of the last refresh, in minutes: the
     *  window left less the minutes still needed. Negative means a drop is
     *  already short; null when nothing is left to earn. */
    slack_minutes: number | null;
    /** The game's place in the priority list, counting from 1, or 0 when the
     *  list does not name the game. */
    priority_rank: number;
    /** The game being mined now. It is not always the first row: a refresh holds
     *  the current campaign until another can take over. */
    mining: boolean;
    /** The campaign a person picked, which outranks the ranking while it can
     *  still be earned. */
    manual: boolean;
}

/** What the one watched channel is watched for. */
export type WatchMode = 'none' | 'drops' | 'points';

/** Why a channel is watched for its points, or why Fall earns drops although
 *  points come first. "" while drops are earned as usual. */
export type WatchReason =
    | ''
    /** Points: there is no drop to earn. */
    | 'idle'
    /** Points: a person started this stream. */
    | 'by_hand'
    /** Points: the channel wears the star. */
    | 'before_drops'
    /** Points: they come first. */
    | 'points_first'
    /** Points come first and no channel is live, so Fall earns drops. */
    | 'gap'
    /** The same, but drops are off for that time. */
    | 'waiting'
    /** Points come first and a person sent Fall to a drop channel. */
    | 'drop_by_hand';

/** A drop that is lost unless Fall starts on it in time. */
export interface DropAtRisk {
    drop: Drop;
    switch_by: string;
}

export interface Status {
    state: string;
    detail: string;
    login: string;
    user_id: string;
    channel: Channel | null;
    campaign: Campaign | null;
    drop: Drop | null;
    /** The first games of the ranking, and how many it holds in all. */
    queue: QueueEntry[];
    queue_total: number;
    /** Why the campaign being mined is not the first of the queue, when the
     *  last pick kept it: manual, no_channel, slack_margin or deadline. */
    hold_reason: string;
    stopped: boolean;
    running: boolean;
    signed_in: boolean;
    claimed_total: number;
    claimed_today: number;
    last_heartbeat: string;
    last_refresh: string;
    last_error: string;
    settings: Settings;
    channels: ChannelView[];
    watch_mode: WatchMode;
    watch_reason: WatchReason;
    /** Channel points come before drops. */
    points_first: boolean;
    /** The drop that runs out of time first while points come before it. */
    drop_at_risk: DropAtRisk | null;
}

export interface Claim {
    drop_id: string;
    drop_name: string;
    campaign_id: string;
    game: string;
    game_slug: string;
    rewards: string;
    claimed_at: string;
    /** The picture of the reward, or "" when Fall never saw one. */
    image_url: string;
}

/** One day of the statistics. */
export interface DayStatistics {
    /** The local day, YYYY-MM-DD. */
    day: string;
    minutes: number;
    drops: number;
}

/** What one game brought in the window of the statistics. */
export interface GameStatistics {
    game: string;
    game_slug: string;
    box_art_url: string;
    minutes: number;
    drops: number;
}

export interface Statistics {
    /** The first day Fall counted watch time, or null before that. */
    since: string | null;
    /** Every day of the window, oldest first, today last. */
    days: DayStatistics[];
    games: GameStatistics[];
}

export interface LogEntry {
    id: number;
    time: string;
    level: string;
    message: string;
}

export interface SignInInfo {
    signed_in: boolean;
    /** When the token was stored; null while signed out. */
    updated_at: string | null;
    /** Twitch refused the stored token, so Fall is signed out until the next sign-in. */
    token_rejected: boolean;
}

/** The account as Twitch shows it. */
export interface Profile {
    display_name: string;
    /** "" when Twitch named no picture. */
    profile_image_url: string;
}

/** The answer of a sign-out. Fall forgets the token either way; `revoked` says
 *  whether Twitch confirmed that the token no longer works. */
export interface SignOutResult {
    ok: boolean;
    revoked: boolean;
}

export type BetStrategy = 'VALUE' | 'SMART' | 'PERCENTAGE' | 'HIGH_ODDS' | 'MOST_VOTED';

export interface PointsSettings {
    claim_chests: boolean;
    /** Lowercase logins, in priority order. */
    idle_channels: string[];
    points_first: boolean;
    /** While points come first and no channel is live: earn drops, or wait. */
    drops_while_offline: boolean;
    /** The logins of the list that come before drops all the time. */
    before_drops: string[];
    make_predictions: boolean;
    bet_strategy: BetStrategy;
    bet_percentage: number;
    bet_max_points: number;
    bet_minimum_points: number;
    /** SMART only: the vote-share gap in percentage points. */
    bet_percentage_gap: number;
    /** Seconds before the lock. */
    bet_delay_seconds: number;
}

export interface PointsChannelView {
    channel_id: string;
    login: string;
    display_name: string;
    /** null when the channel has no points programme, or before the first poll. */
    balance: number | null;
    points_enabled: boolean;
    streak_today: boolean;
}

export interface ChestView {
    channel_login: string;
    /** null until Twitch reports the exact amount. */
    points: number | null;
    at: string;
}

export type PredictionStatus =
    | 'ACTIVE'
    | 'LOCKED'
    | 'RESOLVE_PENDING'
    | 'RESOLVED'
    | 'CANCEL_PENDING'
    | 'CANCELED'
    | (string & {});

export interface OpenPredictionView {
    event_id: string;
    channel_login: string;
    title: string;
    status: PredictionStatus;
    /** When the planned bet fires; null when none is planned. */
    bet_at: string | null;
    /** Why no bet is planned. */
    skip_reason: string;
}

export interface IdleChannelView {
    login: string;
    /** null until Fall checked the channel. */
    online: boolean | null;
    watching: boolean;
}

/** Name and picture of any channel. */
export interface ChannelFace {
    id: string;
    /** Lowercase. */
    login: string;
    display_name: string;
    /** 70 pixels wide, or "" when Twitch named no picture. */
    profile_image_url: string;
}

/** A channel the signed-in account follows, as the idle list picker shows it. */
export interface FollowedChannel {
    id: string;
    /** Lowercase, as the idle list stores it. */
    login: string;
    display_name: string;
    /** "" when Twitch named no picture. */
    profile_image_url: string;
    live: boolean;
    viewers: number;
}

export interface PointsStatus {
    mode: WatchMode;
    watching: PointsChannelView | null;
    earned_today: number;
    prediction_net_today: number;
    last_chest: ChestView | null;
    open_predictions: OpenPredictionView[];
    idle_channels: IdleChannelView[];
}

export interface ChannelBalanceView {
    channel_id: string;
    login: string;
    display_name: string;
    balance: number;
    session_gain: number;
    updated_at: string;
    streak_today: boolean;
}

export interface BalancePoint {
    at: string;
    balance: number;
}

export type BetResult = 'PENDING' | 'WIN' | 'LOSE' | 'REFUNDED' | 'UNKNOWN';

export interface PredictionRecord {
    event_id: string;
    channel_id: string;
    channel_login: string;
    title: string;
    strategy: BetStrategy;
    outcome_id: string;
    outcome_title: string;
    points_bet: number;
    result: BetResult;
    /** Gross payout including the stake; 0 for a loss. */
    points_won: number;
    placed_at: string;
    settled_at: string | null;
    diagnostics: {
        top_pct: number | null;
        second_pct: number | null;
        gap: number | null;
        edge: number | null;
        stake_fraction: number | null;
    };
    market: { id: string; users: number; points: number }[];
    payout: number;
    voters: number;
    transaction_id: string;
}

/** The props the settings page renders with. */
export interface SettingsPage {
    settings: Settings;
    points: PointsSettings;
    login: string;
    signIn: SignInInfo;
    /** Whether Windows starts Fall at sign-in, read from the registry. */
    autostart: boolean;
}

/** A failed command. The message is the sentence Rust wrote for a person; the
 *  command name stays for the console. */
export class RequestError extends Error {
    constructor(
        message: string,
        readonly command: string,
    ) {
        super(message);
    }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    try {
        return await invoke<T>(command, args);
    } catch (problem) {
        // A Rust `Err(String)` arrives as a bare string. Pages test
        // `problem instanceof Error && problem.message !== ''`, so it is wrapped,
        // or every sentence from Rust would be replaced by a page's fallback.
        const message = problem instanceof Error ? problem.message : String(problem);
        console.error(`${command} failed`, message);

        throw new RequestError(message, command);
    }
}

type Ok = { ok: boolean };

export const api = {
    status: () => call<Status>('get_status'),
    campaigns: () => call<{ campaigns: CampaignView[]; updated_at: string }>('get_campaigns'),
    claims: (limit = 50) => call<{ claims: Claim[] }>('get_claims', { limit }),
    statistics: (days: number) => call<Statistics>('get_statistics', { days }),
    games: () => call<{ games: GameView[]; settings: Settings }>('get_games'),
    /** Every game on Twitch whose name matches `query`, not only those with a campaign. */
    searchGames: (query: string) => call<{ games: Game[] }>('search_games', { query }),
    /** Name and picture of the channels Twitch knows among these. */
    channelFaces: (ids: string[], logins: string[]) =>
        call<{ channels: ChannelFace[] }>('get_channel_faces', { ids, logins }),
    watchChannel: (id: string) => call<Ok>('watch_channel', { id }),
    settings: () => call<Settings>('get_settings'),
    // A partial write: Rust merges it, so a page sends only the fields it owns
    // and never puts a stale copy of the others back.
    updateSettings: (patch: Partial<Settings>) => call<Settings>('update_settings', { patch }),
    start: () => call<{ state: string }>('miner_start'),
    stop: () => call<{ state: string }>('miner_stop'),
    refresh: () => call<Ok>('miner_refresh'),
    logs: (after: number, limit: number) => call<{ entries: LogEntry[] }>('get_logs', { after, limit }),
    /** Streams every log line after `after` into `onEntry`. The answer is the
     *  subscription id `unsubscribeLogs` frees. */
    subscribeLogs: (after: number, onEntry: (entry: LogEntry) => void) => {
        const channel = new IpcChannel<LogEntry>();
        channel.onmessage = onEntry;

        return call<number>('subscribe_logs', { after, onEvent: channel });
    },
    unsubscribeLogs: (id: number) => call<void>('unsubscribe_logs', { id }),
    signIn: () => call<SignInInfo>('get_sign_in'),
    /** Opens Twitch's sign-in page in its own window and resolves once Fall has
     *  validated and stored the token it returned. */
    signInWithTwitch: () => call<Ok & { login: string; user_id: string }>('twitch_sign_in'),
    profile: () => call<Profile>('get_profile'),
    logout: () => call<SignOutResult>('twitch_sign_out'),
    settingsPage: async (): Promise<SettingsPage> => {
        const [settings, points, status, signIn, autostart] = await Promise.all([
            api.settings(),
            api.pointsSettings(),
            api.status(),
            api.signIn(),
            api.autostart(),
        ]);

        return { settings, points, login: status.login, signIn, autostart };
    },
    /** The newest released version, or null when there is none. */
    latestVersion: () => call<string | null>('get_latest_version'),
    autostart: () => call<boolean>('get_autostart'),
    /** Answers what the registry says after the change. */
    setAutostart: (enabled: boolean) => call<boolean>('set_autostart', { enabled }),

    pointsSettings: () => call<PointsSettings>('get_points_settings'),
    updatePointsSettings: (patch: Partial<PointsSettings>) => call<PointsSettings>('update_points_settings', { patch }),
    pointsStatus: () => call<PointsStatus>('get_points_status'),
    balances: () => call<{ channels: ChannelBalanceView[] }>('get_channel_balances'),
    balanceHistory: (channelId: string, days: number) =>
        call<{ channel_id: string; points: BalancePoint[] }>('get_balance_history', { channelId, days }),
    predictions: (limit = 100) => call<{ predictions: PredictionRecord[] }>('get_predictions', { limit }),
    nextIdleChannel: () => call<Ok>('next_idle_channel'),
    /** Watches a live channel for its points until its stream ends. */
    watchForPoints: (login: string) => call<Ok>('watch_for_points', { login }),
    /** Leaves the points channel that comes before drops. */
    backToDrops: () => call<Ok>('back_to_drops'),
    followedChannels: () => call<{ channels: FollowedChannel[] }>('get_followed_channels'),
};
