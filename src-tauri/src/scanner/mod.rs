pub(crate) mod coverage;
pub mod engine;
mod measurement_memo;
pub mod observation;
pub mod relationship;
pub mod retention;
mod shared_storage;
pub mod size;
pub mod walker;

#[cfg(test)]
mod gpu_cache_tests;

pub use engine::{ScanEngine, ScanSources};
pub use observation::{
    NoRootProgress, RootProgressSink, ScanLimits, SignatureScan, TraversalCounters, WalkContext,
};
pub use size::{
    allocated_bytes, get_allocated_size, PathMeasurement, SizeCalculator, SizeCalculatorMeasurement,
};
pub use walker::DirectoryScanner;

/// Ends the name of a row for a folder whose list could not be read to its end.
pub(crate) const SCAN_INCOMPLETE: &str = " (scan incomplete)";

#[cfg(test)]
mod cache_coverage_tests;
