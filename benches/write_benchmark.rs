mod common;

use criterion::{criterion_group, criterion_main, Criterion};
use quick_tcx::*;

const WHITESPACE_FOLDER_CHILDREN: usize = 1_024;

/// A separate workload for the schema-aware attribute escaping path. The
/// established synthetic database and its read benchmark remain unchanged.
fn synthetic_whitespace_database(trackpoints: usize) -> TrainingCenterDatabase {
    let mut db = common::synthetic_database(trackpoints);
    let child = |index: usize| HistoryFolder {
        folders: None,
        activity_refs: None,
        weeks: None,
        notes: None,
        name: Some(format!("A\tB\nC\rD & < > \" ' {}", index)),
    };
    let empty = |name: &str| HistoryFolder {
        folders: None,
        activity_refs: None,
        weeks: None,
        notes: None,
        name: Some(name.to_string()),
    };
    let running = HistoryFolder {
        folders: Some((0..WHITESPACE_FOLDER_CHILDREN).map(child).collect()),
        activity_refs: None,
        weeks: None,
        notes: None,
        name: Some("root".to_string()),
    };
    let multi_sport = MultiSportFolder {
        folders: None,
        multisport_activity_refs: None,
        weeks: None,
        notes: None,
        name: Some("multi".to_string()),
    };
    db.folders = Some(Folders {
        history: Some(History {
            running: Some(running),
            biking: Some(empty("biking")),
            other: Some(empty("other")),
            multi_sport: Some(multi_sport),
        }),
        workouts: None,
        courses: None,
    });
    db
}

fn criterion_benchmark(c: &mut Criterion) {
    println!(
        "existing_fixture bytes={} trackpoints={}",
        include_bytes!("../test_resources/test.tcx.xml").len(),
        common::EXISTING_TRACKPOINTS
    );
    let existing = quick_tcx::read(&include_bytes!("../test_resources/test.tcx.xml")[..]).unwrap();
    c.bench_function("write/existing_fixture", |b| {
        b.iter(|| {
            let mut sink = std::io::sink();
            quick_tcx::write(criterion::black_box(&existing), &mut sink).unwrap();
        })
    });

    let synthetic_xml = common::synthetic_xml(common::SYNTHETIC_TRACKPOINTS);
    println!(
        "synthetic_large bytes={} trackpoints={}",
        synthetic_xml.len(),
        common::SYNTHETIC_TRACKPOINTS
    );
    let synthetic = common::synthetic_database(common::SYNTHETIC_TRACKPOINTS);
    c.bench_function("write/synthetic_large", |b| {
        b.iter(|| {
            let mut sink = std::io::sink();
            quick_tcx::write(criterion::black_box(&synthetic), &mut sink).unwrap();
        })
    });

    let whitespace = synthetic_whitespace_database(common::SYNTHETIC_TRACKPOINTS);
    let mut whitespace_xml = Vec::new();
    quick_tcx::write(&whitespace, &mut whitespace_xml).unwrap();
    println!(
        "whitespace_heavy bytes={} trackpoints={} folder_children={}",
        whitespace_xml.len(),
        common::SYNTHETIC_TRACKPOINTS,
        WHITESPACE_FOLDER_CHILDREN
    );
    c.bench_function("write/whitespace_heavy", |b| {
        b.iter(|| {
            let mut sink = std::io::sink();
            quick_tcx::write(criterion::black_box(&whitespace), &mut sink).unwrap();
        })
    });
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
