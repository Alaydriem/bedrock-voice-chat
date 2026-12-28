use chrono::{DateTime, NaiveTime, TimeDelta, TimeZone};

/// Where a track starts, as the `bext` chunk states it: samples since local midnight.
pub struct TimeReference;

impl TimeReference {
    const MINUTES_PER_DAY: i64 = 24 * 60;

    /// Counts the time that really passed since midnight, so a clock change earlier in the
    /// day does not move the track.
    pub fn samples_since_midnight<Tz: TimeZone>(start: &DateTime<Tz>, sample_rate: u32) -> u64 {
        let midnight = Self::start_of_day(start);
        let ms_since_midnight = (start.timestamp_millis() - midnight.timestamp_millis()) as u64;

        // Multiplied first, so that 44,100 Hz stays exact to one sample
        ms_since_midnight * u64::from(sample_rate) / 1000
    }

    /// The first moment of the local day. A clock change at midnight can repeat 00:00, where
    /// the first one counts, or skip it, where the day starts at the first minute that exists.
    fn start_of_day<Tz: TimeZone>(moment: &DateTime<Tz>) -> DateTime<Tz> {
        let zone = moment.timezone();
        let midnight = moment.naive_local().date().and_time(NaiveTime::MIN);

        (0..Self::MINUTES_PER_DAY)
            .find_map(|minute| {
                zone.from_local_datetime(&(midnight + TimeDelta::minutes(minute)))
                    .earliest()
            })
            .unwrap_or_else(|| moment.clone())
    }
}
