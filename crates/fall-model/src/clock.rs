//! Wall-clock time behind a trait: "now" and "today" come from one place. Sleeping and timers use
//! `tokio::time`.

use chrono::{DateTime, Local, NaiveDate, NaiveTime, TimeZone, Utc};

/// The current time and the local calendar day.
pub trait Clock: Send + Sync {
    /// Now, in UTC.
    fn now(&self) -> DateTime<Utc>;

    /// The local calendar day that contains `at`, as a half-open UTC range `[start, end)`.
    fn local_day(&self, at: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>);

    /// The date of the local calendar day that contains `at`.
    fn local_date(&self, at: DateTime<Utc>) -> NaiveDate;
}

/// The real clock and the machine's time zone.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }

    fn local_day(&self, at: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
        day_bounds(&Local, at)
    }

    fn local_date(&self, at: DateTime<Utc>) -> NaiveDate {
        date_in(&Local, at)
    }
}

pub(crate) fn date_in<Tz: TimeZone>(zone: &Tz, at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(zone).date_naive()
}

pub(crate) fn day_bounds<Tz: TimeZone>(zone: &Tz, at: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
    let date = date_in(zone, at);
    let start_of = |day: NaiveDate| {
        zone.from_local_datetime(&day.and_time(NaiveTime::MIN))
            .earliest()
            .map(|local| local.with_timezone(&Utc))
            // A day that starts inside a DST gap: use the UTC midnight as a stand-in.
            .unwrap_or_else(|| day.and_time(NaiveTime::MIN).and_utc())
    };
    let next = date.succ_opt().unwrap_or(date);
    (start_of(date), start_of(next))
}
