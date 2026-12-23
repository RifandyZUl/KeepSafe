//! Warranty status and reminder scheduling rules.
//!
//! Dates are calendar dates (`NaiveDate`). Time zones never shift a DATE; the
//! caller supplies "today" in the user's chosen time zone.

use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};

/// Number of days before expiry when an active warranty becomes "expiring soon".
pub const EXPIRING_SOON_DAYS: i64 = 30;
/// Default reminder offsets in days before `end_date`.
pub const DEFAULT_REMINDER_OFFSETS: [i32; 3] = [30, 14, 7];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarrantyStatus {
    Unknown,
    Active,
    ExpiringSoon,
    Expired,
}

impl WarrantyStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Active => "active",
            Self::ExpiringSoon => "expiring_soon",
            Self::Expired => "expired",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "unknown" => Some(Self::Unknown),
            "active" => Some(Self::Active),
            "expiring_soon" => Some(Self::ExpiringSoon),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }
}

/// Compute status from dates, never from a mutable stored column.
///
/// Inclusive boundary: `today == end_date` is still active and expiring soon
/// (zero days remaining). `today > end_date` is expired. A missing end date is
/// unknown and is never assumed expired.
pub fn warranty_status(
    _start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    today: NaiveDate,
) -> WarrantyStatus {
    let Some(end) = end_date else {
        return WarrantyStatus::Unknown;
    };
    if today > end {
        WarrantyStatus::Expired
    } else if (end - today).num_days() <= EXPIRING_SOON_DAYS {
        WarrantyStatus::ExpiringSoon
    } else {
        WarrantyStatus::Active
    }
}

/// Whole calendar days until `end_date`; negative means already expired.
pub fn days_remaining(end_date: Option<NaiveDate>, today: NaiveDate) -> Option<i64> {
    end_date.map(|end| (end - today).num_days())
}

pub fn validate_date_range(start_date: Option<NaiveDate>, end_date: Option<NaiveDate>) -> bool {
    match (start_date, end_date) {
        (Some(start), Some(end)) => end >= start,
        _ => true,
    }
}

/// A reminder slot that should exist for an active, non-deleted warranty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderSlot {
    pub offset_days: i32,
    pub scheduled_for: NaiveDate,
}

/// Materialize logical reminder slots for a warranty.
///
/// Only dates on or after `today` are created. Offsets whose date already
/// passed are skipped. The result is deterministic and deduplicated, so the
/// caller can reconcile it with the unique database constraint.
pub fn reminder_slots(end_date: NaiveDate, today: NaiveDate, offsets: &[i32]) -> Vec<ReminderSlot> {
    let mut slots: Vec<ReminderSlot> = offsets
        .iter()
        .copied()
        .filter(|offset| (0..=365).contains(offset))
        .filter_map(|offset| {
            let scheduled_for = end_date.checked_sub_days(Days::new(offset as u64))?;
            (scheduled_for >= today).then_some(ReminderSlot {
                offset_days: offset,
                scheduled_for,
            })
        })
        .collect();
    slots.sort_by(|a, b| {
        a.scheduled_for
            .cmp(&b.scheduled_for)
            .then(a.offset_days.cmp(&b.offset_days))
    });
    slots.dedup_by(|a, b| a.offset_days == b.offset_days && a.scheduled_for == b.scheduled_for);
    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn status_boundaries_are_inclusive() {
        let today = date(2026, 12, 17);
        assert_eq!(warranty_status(None, None, today), WarrantyStatus::Unknown);
        assert_eq!(
            warranty_status(Some(date(2026, 1, 1)), None, today),
            WarrantyStatus::Unknown
        );
        assert_eq!(
            warranty_status(None, Some(today), today),
            WarrantyStatus::ExpiringSoon
        );
        assert_eq!(
            warranty_status(None, Some(date(2026, 12, 18)), today),
            WarrantyStatus::ExpiringSoon
        );
        assert_eq!(
            warranty_status(None, Some(date(2027, 1, 16)), today),
            WarrantyStatus::ExpiringSoon
        );
        assert_eq!(
            warranty_status(None, Some(date(2027, 1, 17)), today),
            WarrantyStatus::Active
        );
        assert_eq!(
            warranty_status(None, Some(date(2026, 12, 16)), today),
            WarrantyStatus::Expired
        );
    }

    #[test]
    fn days_remaining_handles_unknown_and_negative() {
        let today = date(2026, 12, 17);
        assert_eq!(days_remaining(None, today), None);
        assert_eq!(days_remaining(Some(today), today), Some(0));
        assert_eq!(days_remaining(Some(date(2026, 12, 15)), today), Some(-2));
    }

    #[test]
    fn date_range_allows_missing_dates_and_equal_dates() {
        assert!(validate_date_range(None, None));
        assert!(validate_date_range(Some(date(2026, 1, 1)), None));
        assert!(validate_date_range(
            Some(date(2026, 1, 1)),
            Some(date(2026, 1, 1))
        ));
        assert!(!validate_date_range(
            Some(date(2026, 1, 2)),
            Some(date(2026, 1, 1))
        ));
    }

    #[test]
    fn reminder_slots_skip_past_dates_and_sort_chronologically() {
        let today = date(2026, 12, 17);
        let end = date(2027, 1, 10);
        let slots = reminder_slots(end, today, &DEFAULT_REMINDER_OFFSETS);
        // 30 days before = Dec 11 (past), 14 days = Dec 27, 7 days = Jan 3.
        assert_eq!(
            slots,
            vec![
                ReminderSlot {
                    offset_days: 14,
                    scheduled_for: date(2026, 12, 27)
                },
                ReminderSlot {
                    offset_days: 7,
                    scheduled_for: date(2027, 1, 3)
                },
            ]
        );
    }

    #[test]
    fn reminder_slots_include_today_and_leap_day() {
        let today = date(2028, 2, 29);
        let slots = reminder_slots(date(2028, 3, 30), today, &[30, 14, 7]);
        assert_eq!(slots.len(), 3);
        assert_eq!(slots[0].scheduled_for, date(2028, 2, 29)); // leap day + 30 days
        assert!(slots.iter().all(|slot| slot.scheduled_for >= today));
    }

    #[test]
    fn reminder_slots_deduplicate_offsets() {
        let today = date(2026, 1, 1);
        let slots = reminder_slots(date(2027, 1, 1), today, &[7, 7, 30]);
        assert_eq!(slots.len(), 2);
    }
}
