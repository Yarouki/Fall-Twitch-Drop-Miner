//! Watch time and claimed drops by local day and by game (`get_statistics`). Pure.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use fall_model::Campaign;
use fall_model::dto::{DayStatistics, GameStatistics, Statistics};
use fall_model::store::WatchTime;

use crate::views::{games_by_name, name_key};

/// What one day or one game adds up to.
#[derive(Default)]
struct Count {
    seconds: i64,
    drops: i64,
}

impl Count {
    fn minutes(&self) -> i64 {
        self.seconds / 60
    }
}

/// The days from `first` to `today` and the games of the same days. `since` is the first day
/// with watch time at all, `drops` the local day and game of each claim; what lies outside the
/// window is left out. Time on a channel that named no game counts for its day only, and a game
/// without a whole minute or a drop is not listed.
pub fn statistics(
    first: NaiveDate,
    today: NaiveDate,
    since: Option<NaiveDate>,
    watched: Vec<WatchTime>,
    drops: Vec<(NaiveDate, String)>,
    inventory: &[Campaign],
) -> Statistics {
    let window = first.iter_days().take_while(|day| *day <= today);
    let mut days: BTreeMap<NaiveDate, Count> = window.map(|day| (day, Count::default())).collect();
    let mut games: HashMap<String, Count> = HashMap::new();
    for WatchTime { day, game, seconds } in watched {
        let Some(count) = days.get_mut(&day) else { continue };
        count.seconds += seconds;
        games.entry(game).or_default().seconds += seconds;
    }
    for (day, game) in drops {
        let Some(count) = days.get_mut(&day) else { continue };
        count.drops += 1;
        games.entry(game).or_default().drops += 1;
    }
    let days = days.into_iter().map(|(day, count)| DayStatistics { day, minutes: count.minutes(), drops: count.drops });
    Statistics { since, days: days.collect(), games: game_rows(games, inventory) }
}

fn game_rows(games: HashMap<String, Count>, inventory: &[Campaign]) -> Vec<GameStatistics> {
    let known = games_by_name(inventory);
    let mut rows: Vec<GameStatistics> = games
        .into_iter()
        .filter(|(game, count)| !game.is_empty() && (count.minutes() > 0 || count.drops > 0))
        .map(|(game, count)| {
            let art = known.get(&name_key(&game));
            GameStatistics {
                game_slug: art.map(|game| game.slug.clone()).unwrap_or_default(),
                box_art_url: art.map(|game| game.box_art_url.clone()).unwrap_or_default(),
                minutes: count.minutes(),
                drops: count.drops,
                game,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.minutes.cmp(&a.minutes).then_with(|| b.drops.cmp(&a.drops)).then_with(|| a.game.cmp(&b.game))
    });
    rows
}
