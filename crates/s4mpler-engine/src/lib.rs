//! Real-time playback engine of s4mpler: Voices, Pads and offline render.
//!
//! No I/O, no UI and no device code live here (see `docs/specs/v1-overview.md`).

/// Fills one output buffer. The audio device callback calls this on the
/// real-time audio thread for every buffer it renders.
pub fn process(output: &mut [f32], gain: f32) {
    let mut scratch = vec![0.0_f32; output.len()];
    for (sample, out) in scratch.iter_mut().zip(output.iter_mut()) {
        *sample = *out * gain;
        *out = *sample;
    }
}
