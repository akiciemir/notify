//! Quiet hours: a weekly schedule plus manual and "mute for an hour" switches.

use crate::config::{QuietRange, Weekday};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub weekday: Weekday,
    /// Minutes after local midnight.
    pub minute: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QuietState {
    pub manual: bool,
    pub muted_until_ms: Option<i64>,
}

fn prev(d: Weekday) -> Weekday {
    Weekday::ALL[(d as usize + 6) % 7]
}

/// `from < to`: same day. `from > to`: runs past midnight and belongs to the day it starts.
/// `from == to`: the whole day.
pub fn in_schedule(schedule: &[QuietRange], t: LocalTime) -> bool {
    schedule.iter().any(|r| {
        let on = |d: Weekday| r.days.contains(&d);
        match r.from.cmp(&r.to) {
            std::cmp::Ordering::Less => on(t.weekday) && (r.from..r.to).contains(&t.minute),
            std::cmp::Ordering::Equal => on(t.weekday),
            std::cmp::Ordering::Greater => {
                (on(t.weekday) && t.minute >= r.from) || (on(prev(t.weekday)) && t.minute < r.to)
            }
        }
    })
}

impl QuietState {
    pub fn active(&self, schedule: &[QuietRange], t: LocalTime, now_ms: i64) -> bool {
        self.manual
            || self.muted_until_ms.is_some_and(|until| now_ms < until)
            || in_schedule(schedule, t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(weekday: Weekday, h: u16, m: u16) -> LocalTime {
        LocalTime {
            weekday,
            minute: h * 60 + m,
        }
    }

    fn range(days: &[Weekday], from: u16, to: u16) -> Vec<QuietRange> {
        vec![QuietRange {
            days: days.to_vec(),
            from,
            to,
        }]
    }

    #[test]
    fn same_day_range() {
        let s = range(&[Weekday::Sat], 13 * 60, 15 * 60);
        assert!(in_schedule(&s, at(Weekday::Sat, 13, 0)));
        assert!(in_schedule(&s, at(Weekday::Sat, 14, 59)));
        assert!(!in_schedule(&s, at(Weekday::Sat, 15, 0)));
        assert!(!in_schedule(&s, at(Weekday::Sun, 14, 0)));
    }

    #[test]
    fn overnight_range_belongs_to_start_day() {
        let s = range(&[Weekday::Mon], 23 * 60, 8 * 60);
        assert!(in_schedule(&s, at(Weekday::Mon, 23, 30)));
        assert!(in_schedule(&s, at(Weekday::Tue, 2, 0)));
        assert!(!in_schedule(&s, at(Weekday::Mon, 2, 0)));
        assert!(!in_schedule(&s, at(Weekday::Tue, 23, 30)));
        assert!(!in_schedule(&s, at(Weekday::Tue, 8, 0)));
        // Sunday night runs into Monday morning.
        let s = range(&[Weekday::Sun], 23 * 60, 8 * 60);
        assert!(in_schedule(&s, at(Weekday::Mon, 7, 59)));
    }

    #[test]
    fn equal_bounds_mean_all_day() {
        let s = range(&[Weekday::Wed], 0, 0);
        assert!(in_schedule(&s, at(Weekday::Wed, 0, 0)));
        assert!(in_schedule(&s, at(Weekday::Wed, 23, 59)));
        assert!(!in_schedule(&s, at(Weekday::Thu, 0, 0)));
    }

    #[test]
    fn manual_and_mute_until() {
        let t = at(Weekday::Mon, 12, 0);
        assert!(!QuietState::default().active(&[], t, 1000));
        let manual = QuietState {
            manual: true,
            muted_until_ms: None,
        };
        assert!(manual.active(&[], t, 1000));
        let muted = QuietState {
            manual: false,
            muted_until_ms: Some(2000),
        };
        assert!(muted.active(&[], t, 1999));
        assert!(!muted.active(&[], t, 2000));
        let s = range(&[Weekday::Mon], 11 * 60, 13 * 60);
        assert!(QuietState::default().active(&s, t, 1000));
    }
}
