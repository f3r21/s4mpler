# Sync to BPM by pre-rendering with Signalsmith Stretch

When Sync to BPM is on, the stretched Chop is rendered off the audio thread with Signalsmith Stretch (MIT) and cached, and Voices play the cached audio. Stretching per Voice in real time would add the stretcher's latency, tens of milliseconds, to every Pad press and break the 10 ms trigger target. While a render is pending, the Pad plays the Chop unstretched. Signalsmith Stretch is used through FFI to its C++ code first; a Rust port replaces it only after differential tests show its output within the original's own noise floor.

## Considered Options

- Real-time stretching per Voice: trigger latency too high.
- Rubber Band: GPL or paid commercial licence (ADR-0008).
- Bungee: MPL-2.0 and its Rust binding was archived in March 2026.

## Consequences

The M0 spike (#7, `spikes/s4mpler-stretch/`) was a go. Signalsmith Stretch, built from pinned source through the `cc` crate, compiled on the GitHub macOS runner with nothing installed beyond the Rust toolchain and Xcode, and stretched a 4-bar 120 BPM stereo loop at 48 kHz to 100 BPM in 56 ms on one thread, with an output length error of 0 frames. Its `exact()` call writes exactly the number of frames the caller asks for and compensates the stretcher's latency itself. It allocates, which is why it stays off the audio thread (ADR-0005).

A Rust port, ours or one of the pure-Rust ports that appeared in late 2026 (to be audited before use), passes these gates against the pinned C++ before the C++ leaves the release build. Agents translate C and C++ better with tests than in one shot, but still diverge from the original, so differential testing against it is the gate:

1. Build the pinned C++ original as a dev-dependency oracle, and keep it as the regression oracle after the switch.
2. Measure the original's own noise floor: how much its output changes under a −120 dB perturbation of the input. The port stays within that order; bit-exactness is not expected (different FFTs).
3. Sweep stretch ratios 0.25 to 4, pitch ±24 semitones, presets, block sizes 1 to 8192, sample rates, mono and stereo, streaming versus whole-buffer, reset and reuse.
4. Signals: sines, chirps, impulses, pink noise, chords, CC0 drum loops.
5. Metrics: time-domain SNR where phase is deterministic, log-spectral distance, STFT magnitude difference per band, exact output length and latency.
6. Differential fuzzing over random parameters: no NaN, infinity or panic, and bounded spectral deviation.
7. The port's processing follows ADR-0005 and runs within 1.5 times the C++'s time on arm64.
