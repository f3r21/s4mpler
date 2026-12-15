//! Seam 4 of ADR-0010: the app's audio callbacks never allocate or free memory (ADR-0005).
//! The simulated device runs both of them under `assert_no_alloc`, so an allocation or a
//! free inside one aborts this test binary.

mod support;

use cpal::{Error, ErrorKind};
use s4mpler_app::log_subscriber;
use support::{SimulatedDevice, start_app};
use tempfile::TempDir;
use tracing_subscriber::util::SubscriberInitExt as _;

/// The stream errors the app keeps until it logs them: `ERROR_QUEUE_CAPACITY` in
/// `src/audio.rs`.
const ERROR_QUEUE_CAPACITY: usize = 64;

#[test]
fn issue_124_the_error_callback_neither_allocates_nor_frees_when_the_error_queue_is_full() {
    let temp = TempDir::new().expect("create a temporary folder");
    let log = temp.path().join("s4mpler.log");
    let _logging = log_subscriber(log.clone()).set_default();
    let device = SimulatedDevice::new();
    let mut harness = start_app(&device);

    // Each error owns its message, which freeing the error would free too.
    for number in 1..=ERROR_QUEUE_CAPACITY + 1 {
        let message = format!("simulated failure {number}");
        device.report_error(Error::with_message(ErrorKind::BackendError, message));
    }
    harness.run();

    let log = std::fs::read_to_string(&log).expect("the log file is readable");
    let logged = log
        .lines()
        .filter(|line| line.contains("audio output failed: simulated failure "))
        .count();
    assert_eq!(
        logged, ERROR_QUEUE_CAPACITY,
        "the queue was full when the last error came:\n{log}"
    );
}
