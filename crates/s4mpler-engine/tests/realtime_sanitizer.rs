//! The RealtimeSanitizer probe of M0-AC-10. It builds only in the nightly RTSan job,
//! which sets `--cfg s4mpler_rtsan` with `-Zsanitizer=realtime` (ADR-0005), and proves
//! that the sanitizer is really watching: an allocation in a non-blocking context must
//! be reported. The engine tests run in the same job, so a passing probe means their
//! silence counts.

#![cfg(s4mpler_rtsan)]
#![cfg_attr(s4mpler_rtsan, feature(sanitize))]

mod support;

use support::{in_child_process, run_in_child_process};

#[sanitize(realtime = "nonblocking")]
fn allocate_in_a_nonblocking_context() {
    drop(std::hint::black_box(vec![0_u8; 64]));
}

/// RTSan halts the process at its first report, so the allocation runs in a child.
#[test]
fn m0_ac_10_rtsan_reports_an_allocation_in_a_nonblocking_context() {
    if in_child_process() {
        allocate_in_a_nonblocking_context();
        return;
    }

    let child =
        run_in_child_process("m0_ac_10_rtsan_reports_an_allocation_in_a_nonblocking_context");

    let stderr = String::from_utf8_lossy(&child.stderr);
    eprintln!("RTSan probe child ({}), stderr:\n{stderr}", child.status);
    assert!(
        !child.status.success(),
        "the child allocated in a non-blocking context and passed: RTSan is not active"
    );
    assert!(
        stderr.contains("RealtimeSanitizer: unsafe-library-call") && stderr.contains("`malloc`"),
        "the child failed, but not because RTSan reported the allocation"
    );
}
