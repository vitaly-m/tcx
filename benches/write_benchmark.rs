mod common;

use criterion::{criterion_group, criterion_main, Criterion};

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
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
