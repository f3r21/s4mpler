//! Seam 1 of ADR-0010: offline render compared with golden WAV files.

mod support;

use s4mpler_engine::{
    OutputFrame, PadEvent, RenderSettings, SampleRate, render_offline, test_sound,
};
use support::assert_matches_golden;

#[test]
fn m0_ac_06_pad_event_at_frame_0_matches_golden() {
    let settings = RenderSettings {
        sample_rate: SampleRate::from_hz(48_000),
        buffer_size: 128,
        length: 100 * 128,
    };
    let events = [PadEvent::Press { at: OutputFrame(0) }];

    let output = render_offline(settings, &test_sound(), &events).expect("rates match");

    assert_matches_golden("m0_ac_06_pad_event_at_frame_0", &output, 1e-6);
}
