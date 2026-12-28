use bvc_client_lib::audio::recording::renderer::TimeReference;
use chrono::{
    DateTime, FixedOffset, LocalResult, NaiveDate, NaiveDateTime, TimeDelta, TimeZone, Utc,
};

/// A zone with one clock change, at `AT_UTC` Unix seconds, between two offsets in seconds
/// east of UTC.
///
/// The change is in the type because chrono rebuilds a zone from its offset alone.
#[derive(Clone)]
struct ClockChange<const AT_UTC: i64, const BEFORE: i32, const AFTER: i32>;

impl<const AT_UTC: i64, const BEFORE: i32, const AFTER: i32> TimeZone
    for ClockChange<AT_UTC, BEFORE, AFTER>
{
    type Offset = FixedOffset;

    fn from_offset(_: &FixedOffset) -> Self {
        Self
    }

    fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<FixedOffset> {
        self.offset_from_local_datetime(&local.and_hms_opt(0, 0, 0).unwrap())
    }

    fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<FixedOffset> {
        let before = FixedOffset::east_opt(BEFORE).unwrap();
        let after = FixedOffset::east_opt(AFTER).unwrap();
        let utc_from = |offset: i32| {
            (*local - TimeDelta::seconds(i64::from(offset)))
                .and_utc()
                .timestamp()
        };

        match (utc_from(BEFORE) < AT_UTC, utc_from(AFTER) >= AT_UTC) {
            (true, true) => LocalResult::Ambiguous(before, after),
            (true, false) => LocalResult::Single(before),
            (false, true) => LocalResult::Single(after),
            (false, false) => LocalResult::None,
        }
    }

    fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
        self.offset_from_utc_datetime(&utc.and_hms_opt(0, 0, 0).unwrap())
    }

    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
        let seconds = if utc.and_utc().timestamp() < AT_UTC {
            BEFORE
        } else {
            AFTER
        };

        FixedOffset::east_opt(seconds).unwrap()
    }
}

/// 29 March 2026: 02:00 becomes 03:00, at 01:00 UTC.
type NightSkipsAnHour = ClockChange<1_774_746_000, 3_600, 7_200>;
/// 29 March 2026: 00:00 becomes 01:00, at 22:00 UTC of the day before.
type MidnightDoesNotExist = ClockChange<1_774_735_200, 7_200, 10_800>;
/// 1 November 2026: 01:00 becomes 00:00, at 05:00 UTC.
type MidnightHappensTwice = ClockChange<1_793_509_200, -14_400, -18_000>;

fn afternoon_start() -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339("2026-12-27T14:03:07.640-06:00").unwrap()
}

#[test]
fn a_start_keeps_its_milliseconds_at_48000_hz() {
    let samples = TimeReference::samples_since_midnight(&afternoon_start(), 48_000);

    assert_eq!(samples, 2_428_206_720);
}

#[test]
fn a_start_keeps_its_milliseconds_at_44100_hz() {
    let samples = TimeReference::samples_since_midnight(&afternoon_start(), 44_100);

    assert_eq!(samples, 2_230_914_924);
}

#[test]
fn a_start_at_midnight_is_sample_zero() {
    let midnight = DateTime::parse_from_rfc3339("2026-12-27T00:00:00.000-06:00").unwrap();

    assert_eq!(TimeReference::samples_since_midnight(&midnight, 48_000), 0);
}

// 03:30 on the wall is 2.5 hours after midnight, because 02:00 to 03:00 did not happen.
#[test]
fn a_clock_change_counts_the_time_that_really_passed() {
    let start = Utc
        .with_ymd_and_hms(2026, 3, 29, 1, 30, 0)
        .unwrap()
        .with_timezone(&NightSkipsAnHour {});
    assert_eq!(start.naive_local().to_string(), "2026-03-29 03:30:00");

    let samples = TimeReference::samples_since_midnight(&start, 48_000);

    assert_eq!(samples, 9_000 * 48_000);
}

// The day starts at 01:00, so 01:30 is half an hour into it.
#[test]
fn a_day_without_a_midnight_counts_from_its_first_moment() {
    let start = Utc
        .with_ymd_and_hms(2026, 3, 28, 22, 30, 0)
        .unwrap()
        .with_timezone(&MidnightDoesNotExist {});
    assert_eq!(start.naive_local().to_string(), "2026-03-29 01:30:00");

    let samples = TimeReference::samples_since_midnight(&start, 48_000);

    assert_eq!(samples, 1_800 * 48_000);
}

// 02:00 on the wall is 3 hours after the first midnight, because 00:00 to 01:00 repeated.
#[test]
fn a_day_with_two_midnights_counts_from_the_first() {
    let start = Utc
        .with_ymd_and_hms(2026, 11, 1, 7, 0, 0)
        .unwrap()
        .with_timezone(&MidnightHappensTwice {});
    assert_eq!(start.naive_local().to_string(), "2026-11-01 02:00:00");

    let samples = TimeReference::samples_since_midnight(&start, 48_000);

    assert_eq!(samples, 10_800 * 48_000);
}
