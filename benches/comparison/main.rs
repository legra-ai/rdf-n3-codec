//! Time and peak heap use of reading N3, against oxttl's `N3Parser`, and of
//! reading and writing, against that and its `TurtleSerializer`.
//!
//! Run with `cargo bench --bench comparison`. `BENCH_BLOCKS` sets the size of
//! the generated documents, and `BENCH_FILE` names one more document. Without
//! `--bench`, as under `cargo test`, small documents make a smoke test.
//! `BENCH_ONLY` names the only subject to measure, for a profiler.
//! `BENCH_RESULTS` names a file for `scripts/competitor_watch.py`.

mod documents;
mod measure;
mod subjects;

use documents::Document;
use measure::{Measurement, PeakAllocator, Results};
use subjects::Subject;

#[global_allocator]
static ALLOCATOR: PeakAllocator = PeakAllocator::new();

fn main() {
    println!("{}", Measurement::HEADER);
    let mut all = Vec::new();
    let only = std::env::var("BENCH_ONLY").ok();
    for document in Document::all() {
        let measurements: Vec<Measurement> = Subject::ALL
            .into_iter()
            .filter(|subject| subject.takes(&document))
            .filter(|subject| only.as_deref().is_none_or(|only| only == subject.name()))
            .map(|subject| {
                let measurement = Measurement::take(&ALLOCATOR, subject, &document);
                println!("{measurement}");
                measurement
            })
            .collect();
        for pair in measurements.windows(2) {
            assert_eq!(pair[0].statements(), pair[1].statements(), "{}", pair[1]);
        }
        all.extend(measurements);
    }
    Results::from_env().write(&all);
}
