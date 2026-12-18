//! Grouping the list into pinned, today, yesterday and older days.

use crate::model::Notification;

pub type Date = (i32, u8, u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayLabel {
    Pinned,
    Today,
    Yesterday,
    Date(i32, u8, u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayGroup {
    pub label: DayLabel,
    pub items: Vec<Notification>,
}

/// Days since 1970-01-01 (proleptic Gregorian), for "is this yesterday".
fn day_number((y, m, d): Date) -> i64 {
    let (y, m) = if m <= 2 {
        (i64::from(y) - 1, i64::from(m) + 9)
    } else {
        (i64::from(y), i64::from(m) - 3)
    };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Pinned items first in one group, then one group per day, newest first, keeping input order inside.
pub fn group(
    items: Vec<Notification>,
    today: Date,
    to_date: impl Fn(i64) -> Date,
) -> Vec<DayGroup> {
    let today_n = day_number(today);
    let mut pinned = Vec::new();
    let mut days: Vec<DayGroup> = Vec::new();
    for n in items {
        if n.pinned {
            pinned.push(n);
            continue;
        }
        let date = to_date(n.time_ms);
        let label = match today_n - day_number(date) {
            0 => DayLabel::Today,
            1 => DayLabel::Yesterday,
            _ => DayLabel::Date(date.0, date.1, date.2),
        };
        match days.last_mut() {
            Some(g) if g.label == label => g.items.push(n),
            _ => days.push(DayGroup {
                label,
                items: vec![n],
            }),
        }
    }
    let mut out = Vec::new();
    if !pinned.is_empty() {
        out.push(DayGroup {
            label: DayLabel::Pinned,
            items: pinned,
        });
    }
    out.extend(days);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Priority, Source};

    const DAY: i64 = 86_400_000;

    fn note(id: i64, time_ms: i64, pinned: bool) -> Notification {
        Notification {
            id,
            time_ms,
            source: Source::Cli,
            app: "ci".into(),
            title: format!("n{id}"),
            body: String::new(),
            priority: Priority::Normal,
            tags: vec![],
            url: None,
            icon: None,
            pinned,
            read: false,
            shown: true,
            truncated: false,
        }
    }

    /// Test clock: day N after 2026-12-01 is (2026, 12, 1 + N); Dec 1 minus one day is Nov 30.
    fn to_date(ms: i64) -> Date {
        let d = ms.div_euclid(DAY);
        if d < 0 {
            (2026, 11, (31 + d) as u8)
        } else {
            (2026, 12, 1 + d as u8)
        }
    }

    fn labels(groups: &[DayGroup]) -> Vec<DayLabel> {
        groups.iter().map(|g| g.label).collect()
    }

    #[test]
    fn group_today_yesterday_date() {
        let items = vec![
            note(5, 10 * DAY + 5, false),
            note(4, 10 * DAY + 1, false),
            note(3, 9 * DAY, false),
            note(2, 3 * DAY, false),
            note(1, -DAY, false),
        ];
        let g = group(items, (2026, 12, 11), to_date);
        assert_eq!(
            labels(&g),
            vec![
                DayLabel::Today,
                DayLabel::Yesterday,
                DayLabel::Date(2026, 12, 4),
                DayLabel::Date(2026, 11, 30)
            ]
        );
        assert_eq!(
            g[0].items.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![5, 4]
        );
    }

    #[test]
    fn yesterday_across_month() {
        let g = group(vec![note(1, -DAY, false)], (2026, 12, 1), to_date);
        assert_eq!(labels(&g), vec![DayLabel::Yesterday]);
    }

    #[test]
    fn pinned_group_first() {
        let items = vec![
            note(9, DAY, true),
            note(8, 10 * DAY, false),
            note(7, 2 * DAY, true),
        ];
        let g = group(items, (2026, 12, 11), to_date);
        assert_eq!(labels(&g), vec![DayLabel::Pinned, DayLabel::Today]);
        assert_eq!(
            g[0].items.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![9, 7]
        );
    }

    #[test]
    fn empty_input_empty_groups() {
        assert!(group(vec![], (2026, 12, 11), to_date).is_empty());
    }
}
