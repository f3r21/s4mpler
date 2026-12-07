//! Real-time playback engine of s4mpler: Voices, Pads and offline render.
//!
//! No I/O, no UI and no device code live here (see `docs/specs/v1-overview.md`).

/// Fills one output buffer. The audio device callback calls this on the
/// real-time audio thread for every buffer it renders.
pub fn process(output: &mut [f32], gain: f32) {
    for out in output.iter_mut() {
        *out *= gain;
    }
}
