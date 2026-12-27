mod common;

use criterion::{criterion_group, criterion_main, Criterion};

fn criterion_benchmark(c: &mut Criterion) {
    println!(
        "existing_fixture bytes={} trackpoints={}",
        include_bytes!("../test_resources/test.tcx.xml").len(),
        common::EXISTING_TRACKPOINTS
    );
    c.bench_function("read/existing_fixture", |b| {
        b.iter(|| {
            let file = std::fs::File::open("test_resources/test.tcx.xml").unwrap();
            let mut reader = std::io::BufReader::new(file);
            let _result = quick_tcx::read(&mut reader).unwrap();
        })
    });

    let xml = common::synthetic_xml(common::SYNTHETIC_TRACKPOINTS);
    println!(
        "synthetic_large bytes={} trackpoints={}",
        xml.len(),
        common::SYNTHETIC_TRACKPOINTS
    );
    c.bench_function("read/synthetic_large", |b| {
        b.iter(|| {
            let _result = quick_tcx::read(xml.as_slice()).unwrap();
        })
    });
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
