//! Seam 1 of ADR-0010: offline render compared with golden WAV files.

mod support;

use s4mpler_engine::{
    FrameCount, OutputFrame, PadEvent, RenderSettings, SampleRate, render_offline, test_sound,
};
use support::{assert_matches_golden, in_child_process, run_in_child_process};

#[test]
fn m0_ac_06_pad_event_at_frame_0_matches_golden() {
    let settings = RenderSettings {
        sample_rate: SampleRate::from_hz(48_000),
        buffer_size: FrameCount(128),
        length: FrameCount(100 * 128),
    };
    let events = [PadEvent::Press { at: OutputFrame(0) }];

    let output = render_offline(settings, &test_sound(), &events).expect("rates match");

    assert_matches_golden("m0_ac_06_pad_event_at_frame_0", &output, 1e-6);
}

/// Proves the allocation guard that wraps engine processing in tests: an allocation
/// inside it must fail the run. The guard aborts the whole test binary, so the
/// allocation happens in a child process.
#[test]
fn m0_ac_09_allocation_inside_processing_fails_the_test() {
    if in_child_process() {
        assert_no_alloc::assert_no_alloc(|| drop(std::hint::black_box(vec![0_u8; 64])));
        return;
    }

    let child = run_in_child_process("m0_ac_09_allocation_inside_processing_fails_the_test");

    let stderr = String::from_utf8_lossy(&child.stderr);
    assert!(
        !child.status.success(),
        "the child that allocated inside processing passed; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("memory allocation of 64 bytes"),
        "the child failed for another reason than the guard; stderr:\n{stderr}"
    );
}
