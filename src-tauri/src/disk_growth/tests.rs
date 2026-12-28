use super::record::{measured_sizes, GrowthRecord};
use super::*;
use crate::models::{FileSize, ObservationQuality, RiskTier, ScanItem};

const DAY: u64 = 86_400;
const GIB: u64 = 1024 * 1024 * 1024;

fn sizes(entries: &[(&str, u64)]) -> BTreeMap<String, u64> {
    entries
        .iter()
        .map(|(id, bytes)| (id.to_string(), *bytes))
        .collect()
}

fn named(id: &str) -> Option<(String, String)> {
    (id != "dropped").then(|| (format!("The {id}"), String::new()))
}

fn item(signature: &str, bytes: u64, quality: ObservationQuality) -> ScanItem {
    let mut item = ScanItem::mock(
        signature,
        signature,
        signature,
        crate::models::Category::Ai,
        RiskTier::Manual,
        "/Users/me/x",
        FileSize::new(bytes, Some(bytes)),
        1,
    );
    item.quality = quality;
    item
}

#[test]
fn a_location_measured_in_part_is_left_out() {
    let measured = measured_sizes(
        &[
            item("whole", 2, ObservationQuality::Fresh),
            item("whole", 3, ObservationQuality::Fresh),
            item("part", 9, ObservationQuality::Fresh),
            item("part", 1, ObservationQuality::Partial),
            item(
                "@profile:claude:/Users/me/work",
                4,
                ObservationQuality::Fresh,
            ),
        ],
        |id| !id.starts_with('@'),
    );
    assert_eq!(measured, sizes(&[("whole", 5)]));
}

#[test]
fn growth_compares_with_the_entry_about_a_week_earlier() {
    let mut record = GrowthRecord::default();
    record.add(DAY, 50 * GIB, sizes(&[("a", 0)]));
    record.add(
        3 * DAY,
        40 * GIB,
        sizes(&[("a", GIB), ("b", 9 * GIB), ("small", 1)]),
    );
    record.add(8 * DAY, 30 * GIB, sizes(&[("a", 5 * GIB), ("b", 5 * GIB)]));
    record.add(
        10 * DAY,
        20 * GIB,
        sizes(&[
            ("a", 13 * GIB),
            ("b", 8 * GIB),
            ("new", 90 * GIB),
            ("small", 2),
        ]),
    );
    let growth = record.growth(named).unwrap();
    assert_eq!(
        (growth.since, growth.until, growth.days),
        (3 * DAY, 10 * DAY, 7)
    );
    assert_eq!(
        (growth.free_before, growth.free_after),
        (40 * GIB, 20 * GIB)
    );
    // `b` shrank, `small` moved a byte, and `new` was not measured before.
    assert_eq!(growth.grown.len(), 1);
    assert_eq!(growth.grown[0].name, "The a");
    assert_eq!(growth.grown[0].grown_by, 12 * GIB);
}

#[test]
fn one_day_is_not_a_comparison_and_the_latest_scan_of_a_day_wins() {
    let mut record = GrowthRecord::default();
    assert!(record.growth(named).is_none());
    record.add(DAY, 1, sizes(&[("a", 1)]));
    record.add(DAY + 60, 1, sizes(&[("a", 2)]));
    assert!(record.growth(named).is_none());
    record.add(2 * DAY, 1, sizes(&[("a", 2 + GIB), ("dropped", GIB)]));
    let growth = record.growth(named).unwrap();
    assert_eq!((growth.days, growth.grown[0].grown_by), (1, GIB));
}

#[test]
fn a_clock_that_went_back_drops_the_future_and_old_days_are_bounded() {
    let mut record = GrowthRecord::default();
    for day in 1..=200 {
        record.add(day * DAY, 1, sizes(&[("a", day)]));
    }
    let json = serde_json::to_value(&record).unwrap();
    assert_eq!(json["days"].as_array().unwrap().len(), 60);
    record.add(150 * DAY, 1, sizes(&[("a", 1)]));
    assert_eq!(record.growth(named).unwrap().until, 150 * DAY);
}

#[test]
fn nothing_is_written_until_the_app_names_a_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join(RECORD_FILE_NAME);
    let log = GrowthLog::default();
    log.add(sizes(&[("a", 1)]), 1, DAY);
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);

    log.keep_in(file.clone());
    log.add(sizes(&[("a", 1)]), 5, DAY);
    log.add(sizes(&[("a", 2)]), 4, 2 * DAY);
    let saved = log.load().growth(named).unwrap();
    assert_eq!((saved.free_before, saved.free_after), (5, 4));

    std::fs::write(&file, b"{not json").unwrap();
    assert_eq!(log.load(), GrowthRecord::default());
}
