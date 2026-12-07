# Sync to BPM by pre-rendering with Signalsmith Stretch

When Sync to BPM is on, the stretched Chop is rendered off the audio thread with Signalsmith Stretch (MIT) and cached, and Voices play the cached audio. Stretching per Voice in real time would add the stretcher's latency, tens of milliseconds, to every Pad press and break the 10 ms trigger target. While a render is pending, the Pad plays the Chop unstretched. Signalsmith Stretch is used through FFI to its C++ code first; a Rust port replaces it only after differential tests show its output within the original's own noise floor.

## Considered Options

- Real-time stretching per Voice: trigger latency too high.
- Rubber Band: GPL or paid commercial licence (ADR-0008).
- Bungee: MPL-2.0 and its Rust binding was archived in March 2026.
