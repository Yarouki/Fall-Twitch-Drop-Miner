//! Persisted GraphQL operations: names, hashes and variables.
//! Every hash must match byte for byte; update one here when Twitch rotates it.

use serde_json::{Value, json};

/// One persisted query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operation {
    pub name: &'static str,
    pub hash: &'static str,
}

pub const INVENTORY: Operation =
    Operation { name: "Inventory", hash: "8337eb8541b314040b0edde0c09c5c7a2783ba1960aa9edfbf3bac16d0fec404" };
pub const CAMPAIGNS: Operation = Operation {
    name: "ViewerDropsDashboard",
    hash: "c16bb890cc8ce7647a96ee69cd313d423a378a3dedadf630a1017cde18975feb",
};
pub const CAMPAIGN_DETAILS: Operation =
    Operation { name: "DropCampaignDetails", hash: "039277bf98f3130929262cc7c6efd9c141ca3749cb6dca442fc8ead9a53f77c1" };
pub const CLAIM_DROP: Operation = Operation {
    name: "DropsPage_ClaimDropRewards",
    hash: "a455deea71bdc9015b78eb49f4acfbce8baa7ccbedd28e549bb025bd0f751930",
};
pub const PLAYBACK_TOKEN: Operation =
    Operation { name: "PlaybackAccessToken", hash: "ed230aa1e33e07eebb8928504583da78a5173989fadfb1ac94be06a04f3cdbe9" };
pub const GAME_DIRECTORY: Operation =
    Operation { name: "DirectoryPage_Game", hash: "86bcceb4e8b1a51256ff8eed8bd8aae4acacf80d737efe904f84f3aeadf8cafd" };
pub const STREAM_INFO: Operation = Operation {
    name: "VideoPlayerStreamInfoOverlayChannel",
    hash: "198492e0857f6aedead9665c81c5a06d67b25b58034649687124083ff288597d",
};
pub const CURRENT_DROP: Operation = Operation {
    name: "DropCurrentSessionContext",
    hash: "4d06b702d25d652afb9ef835d2a550031f1cf762b193523a92166f40ea3d142b",
};
pub const DELETE_NOTIFICATION: Operation = Operation {
    name: "OnsiteNotifications_DeleteNotification",
    hash: "13d463c831f28ffe17dccf55b3148ed8b3edbbd0ebadd56352f1ff0160616816",
};
pub const CLAIM_COMMUNITY_POINTS: Operation = Operation {
    name: "ClaimCommunityPoints",
    hash: "46aaeebe02c99afdf4fc97c7c0cba964124bf6b0af229395f1f6d1feed05b3d0",
};
pub const CHANNEL_POINTS_CONTEXT: Operation = Operation {
    name: "ChannelPointsContext",
    hash: "374314de591e69925fce3ddc2bcf085796f56ebb8cad67a0daa3165c03adc345",
};
pub const MAKE_PREDICTION: Operation =
    Operation { name: "MakePrediction", hash: "b44682ecc88358817009f20e69d75081b1e58825bb40aa53d5dbadcc17c881d8" };

/// The channels an account follows, newest first. The answer has the list under `user`. Its
/// paging variable is a guess: a cursor it ignores ends the read after the first page instead
/// of looping.
pub const CHANNEL_FOLLOWS: Operation =
    Operation { name: "ChannelFollows", hash: "eecf815273d3d949e5cf0085cc5084cd8a1b5b7b6f7990cf43cb0beadf546907" };

/// A GraphQL query sent as text. Only queries Fall cannot reach through a persisted hash use
/// one, and user text always travels as a variable, never inside the query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawQuery {
    pub name: &'static str,
    pub text: &'static str,
}

/// Every category whose name matches `$q`. Twitch answered it without a token on 2026-12-21
/// with the Android client ID, so the search can retry without one when the token is refused.
pub const SEARCH_GAMES: RawQuery = RawQuery {
    name: "SearchCategories",
    text: "query SearchCategories($q: String!) { searchCategories(query: $q, first: 20) \
           { edges { node { id slug displayName boxArtURL } } } }",
};

/// The followed channels of the token's account, for when `ChannelFollows` is refused or
/// answers in a shape Fall cannot read.
pub const FOLLOWS: RawQuery = RawQuery {
    name: "FollowedChannels",
    text: "query FollowedChannels($after: Cursor) { currentUser { follows(first: 100, after: $after) \
           { edges { cursor node { id login displayName profileImageURL(width: 70) } } \
           pageInfo { hasNextPage } } } }",
};

/// Which of `$logins` stream now and to how many viewers. Twitch answered it without a token on
/// 2026-12-22 with the Android client ID, so it can retry without one like [`SEARCH_GAMES`].
pub const LIVE_CHANNELS: RawQuery = RawQuery {
    name: "LiveChannels",
    text: "query LiveChannels($logins: [String!]) { users(logins: $logins) { login stream { id viewersCount } } }",
};

/// The display name and picture of `$login`, 150 pixels wide so it stays sharp on a scaled
/// screen. Asked by login because `currentUser` is empty without a token, and this query must
/// be able to retry without one like [`SEARCH_GAMES`].
pub const PROFILE: RawQuery = RawQuery {
    name: "Profile",
    text: "query Profile($login: String!) { user(login: $login) { login displayName profileImageURL(width: 150) } }",
};

/// Name and picture of channels, asked by ID and by login at once. Like [`LIVE_CHANNELS`] it can
/// retry without the token.
pub const CHANNEL_FACES: RawQuery = RawQuery {
    name: "ChannelFaces",
    text: "query ChannelFaces($ids: [ID!], $logins: [String!]) { \
           byId: users(ids: $ids) { id login displayName profileImageURL(width: 70) } \
           byLogin: users(logins: $logins) { id login displayName profileImageURL(width: 70) } }",
};

/// Logins one [`LIVE_CHANNELS`] request asks about; Twitch answers at most 100 at once.
pub const LIVE_LOGINS_PER_REQUEST: usize = 100;

/// Channels one follows page asks for.
pub const FOLLOWS_PAGE_SIZE: u32 = 100;
/// Pages one followed-channels read asks for at most, so 2,000 channels.
pub const FOLLOWS_MAX_PAGES: usize = 20;

/// Directory size the engine asks for.
pub const DIRECTORY_LIMIT: u32 = 20;
/// Directory size when a caller passes 0 or less.
pub const DIRECTORY_DEFAULT_LIMIT: u32 = 30;

/// One operation object: `operationName`, `extensions.persistedQuery {version 1, sha256Hash}`
/// and `variables` (omitted when `None`). No query text is ever sent.
pub fn persisted(op: Operation, variables: Option<Value>) -> Value {
    let mut object = json!({
        "operationName": op.name,
        "extensions": { "persistedQuery": { "version": 1, "sha256Hash": op.hash } },
    });
    if let (Some(variables), Some(map)) = (variables, object.as_object_mut()) {
        map.insert("variables".to_owned(), variables);
    }
    object
}

/// One operation object carrying query text: `operationName`, `query` and `variables`.
pub fn raw(query: RawQuery, variables: Value) -> Value {
    json!({ "operationName": query.name, "query": query.text, "variables": variables })
}

/// `{"q": text}` for [`SEARCH_GAMES`].
pub fn search_games_vars(text: &str) -> Value {
    json!({ "q": text })
}

/// `{"logins": [...]}` for [`LIVE_CHANNELS`].
pub fn live_channels_vars(logins: &[&str]) -> Value {
    json!({ "logins": logins })
}

/// `{"ids": [...], "logins": [...]}` for [`CHANNEL_FACES`].
pub fn channel_faces_vars(ids: &[String], logins: &[String]) -> Value {
    json!({ "ids": ids, "logins": logins })
}

/// `{"login": login}` for [`PROFILE`].
pub fn profile_vars(login: &str) -> Value {
    json!({ "login": login })
}

/// `{"limit": 100, "order": "DESC"}` for [`CHANNEL_FOLLOWS`], plus `cursor` after the first
/// page.
pub fn channel_follows_vars(cursor: Option<&str>) -> Value {
    let mut vars = json!({ "limit": FOLLOWS_PAGE_SIZE, "order": "DESC" });
    if let (Some(cursor), Some(map)) = (cursor, vars.as_object_mut()) {
        map.insert("cursor".to_owned(), Value::from(cursor));
    }
    vars
}

/// `{"after": cursor}` for [`FOLLOWS`]; null on the first page.
pub fn follows_vars(cursor: Option<&str>) -> Value {
    json!({ "after": cursor })
}

/// `{"fetchRewardCampaigns": false}` for Inventory and ViewerDropsDashboard.
pub fn reward_campaigns_off() -> Value {
    json!({ "fetchRewardCampaigns": false })
}

/// DropCampaignDetails: despite their names, `channelLogin` carries the account's user ID and
/// `dropID` the campaign ID.
pub fn campaign_details_vars(user_id: &str, campaign_id: &str) -> Value {
    json!({ "channelLogin": user_id, "dropID": campaign_id })
}

/// DirectoryPage_Game: the live channels of a game with drops enabled, busiest first.
pub fn game_directory_vars(slug: &str, limit: u32) -> Value {
    // The persisted query requires `includeCostreaming`, and `false` hid most event channels,
    // which are watched mainly through co-streams.
    json!({
        "limit": limit,
        "slug": slug,
        "imageWidth": 50,
        "includeCostreaming": true,
        "sortTypeIsRecency": false,
        "options": {
            "broadcasterLanguages": [],
            "freeformTags": null,
            "includeRestricted": ["SUB_ONLY_LIVE"],
            "recommendationsContext": { "platform": "web" },
            // Busiest first. `RELEVANCE` is Twitch's own order and may depend on the account.
            "sort": "VIEWER_COUNT",
            "systemFilters": ["DROPS_ENABLED"],
            "tags": [],
            "requestID": "JIRA-VXP-2397",
        },
    })
}

/// PlaybackAccessToken for a live channel on the web player.
pub fn playback_token_vars(login: &str) -> Value {
    json!({
        "isLive": true,
        "isVod": false,
        "login": login,
        "platform": "web",
        "playerType": "site",
        "vodID": "",
    })
}

/// `{"channel": login}` for VideoPlayerStreamInfoOverlayChannel.
pub fn stream_info_vars(login: &str) -> Value {
    json!({ "channel": login })
}

/// `{"channelID": id, "channelLogin": ""}` for DropCurrentSessionContext.
pub fn current_drop_vars(channel_id: &str) -> Value {
    json!({ "channelID": channel_id, "channelLogin": "" })
}

/// `{"input": {"dropInstanceID": id}}`.
pub fn claim_drop_vars(claim_id: &str) -> Value {
    json!({ "input": { "dropInstanceID": claim_id } })
}

/// `{"input": {"id": id}}`.
pub fn delete_notification_vars(notification_id: &str) -> Value {
    json!({ "input": { "id": notification_id } })
}

/// `{"channelLogin": login}` (lowercase) for ChannelPointsContext.
pub fn channel_points_context_vars(login: &str) -> Value {
    json!({ "channelLogin": login.to_lowercase() })
}

/// `{"input": {"claimID": .., "channelID": ..}}`.
pub fn claim_community_points_vars(channel_id: &str, claim_id: &str) -> Value {
    json!({ "input": { "claimID": claim_id, "channelID": channel_id } })
}

/// `{"input": {eventID, outcomeID, points, transactionID}}`; `points` is a JSON integer.
pub fn make_prediction_vars(bet: &fall_model::points::PredictionBet) -> Value {
    json!({
        "input": {
            "eventID": bet.event_id,
            "outcomeID": bet.outcome_id,
            "points": bet.points,
            "transactionID": bet.transaction_id,
        }
    })
}
