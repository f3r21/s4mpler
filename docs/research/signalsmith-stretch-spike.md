# Spike: Signalsmith Stretch through FFI (M0-06)

Ticket #7, acceptance criterion M0-AC-16 of spec #1. Question: can s4mpler build Signalsmith Stretch from C++ source with the `cc` crate, on the GitHub macOS runner, and prerender a stretched Chop fast enough and to the exact length that ADR-0007 and M5-AC-08 require?

## What was built

A throwaway prototype, `spikes/s4mpler-stretch/`, outside the workspace (its own `[workspace]` root, so `cargo xtask ci` and the release build never touch it).

- Signalsmith Stretch 1.3.2 at commit `88061fd4eda56a2353c5d65c74aa3f4ccf76f9da` (2026-10-22) and its dependency Signalsmith Linear at tag `0.6.6` (`7bb1c8f36794d6980080ce817c91f8da8fe56a66`), the tag Stretch's own `CMakeLists.txt` pins. Only the five headers the build needs are vendored, with both licence files; `vendor/PINNED.md` records the origin. https://github.com/Signalsmith-Audio/signalsmith-stretch · https://github.com/Signalsmith-Audio/linear
- `build.rs` compiles a 20-line C++ shim with `cc` 1.13.0 (`cpp(true)`, `std("c++17")`, `define("SIGNALSMITH_USE_ACCELERATE")`) and links the Accelerate framework, which Linear uses for its FFT on Apple platforms. https://docs.rs/cc/1.13.0/cc/struct.Build.html
- The shim exposes one `extern "C"` function over `SignalsmithStretch<float>::exact()`, which stretches a whole buffer into an output buffer of a length the caller chooses (seek for pre-roll, process, flush). The stretcher is seeded, so its output is deterministic.
- `src/main.rs` generates a 4-bar, 120 BPM, stereo, 48 kHz loop (384 000 frames: a 60 Hz kick and a noise click on every beat over a quiet chord), stretches it to 100 BPM with `presetDefault`, five times, and prints the time per run, the output length error in frames, and the onset error of each beat.
- CI job `stretch-spike` in `.github/workflows/ci.yml` builds the spike cold (no cache) on `macos-latest` and runs it.

## Licence (ADR-0008)

Signalsmith Stretch and Signalsmith Linear are both MIT (`LICENSE.txt` in each repository, and the GitHub licence API reports `MIT`). The spike's Rust dependencies are `cc`, `shlex` and `find-msvc-tools`; `cargo deny --manifest-path spikes/s4mpler-stretch/Cargo.toml check licenses bans sources` against the repository's `deny.toml` passes. Accelerate is a system framework. Fits ADR-0008.

## Results

**Does it build through `cc` in CI? Yes.** CI run https://github.com/f3r21/s4mpler/actions/runs/47861923631, job `stretch-spike`, commit `47fefb0`, on the GitHub runner image `macos-26-arm64` (20261130.0538.1, Apple clang 21.0.0 from Xcode 26.6). Nothing beyond the Rust toolchain and the image's Xcode was installed.

| Measure (CI, `macos-latest`) | Value |
|---|---|
| Cold build of the spike, crates.io download included (`time cargo build --release`) | 6.3 s wall (4.2 s user) |
| Whole job, queue excluded (checkout, toolchain install, build, run) | 19 s |
| Input | 384 000 frames: 4 bars at 120 BPM, stereo, 48 kHz (8.000 s) |
| Requested output | 460 800 frames: 4 bars at 100 BPM (9.600 s) |
| Output length error | **0 frames** |
| Time to stretch (5 runs) | **first 56.8 ms**, min 55.5, median 55.8, max 56.8 ms |
| Speed | 172 times faster than real time (output seconds per wall second, median) |
| Beat onset error after stretch | −334 to +10 frames (at most 6.96 ms); detector bias on the input at most 7 frames |

Local run on a developer Apple Silicon Mac, same commit: cold build 6.5 s, stretch median 65 ms (up to 118 ms while other builds were running), length error 0 frames. The onset errors in CI and locally are identical to the frame, so the seeded render is deterministic across machines.

### Reading the numbers

- **Length error.** `exact()` writes exactly the number of frames the caller allocates, so the M5 rule `round(Chop length × Source Tempo / Project Tempo)` is met by construction: the error is 0 frames here, and at most the 0.5 frame of that rounding for ratios that do not divide evenly. The stretcher's latency is compensated inside `exact()` (it uses `outputSeek` for pre-roll and `flush` for the tail), so the caller needs no offset bookkeeping.
- **Onsets.** The detector (first sample at 30 % of the local peak) finds the input beats within 7 frames. After stretching, beats land between −334 and +10 frames of the grid (under 7 ms). The errors are early, not late: the 120 ms analysis block smears each transient's energy ahead of it. This is a property of a phase vocoder, not of the FFI, and it is not drift: the last beat is no further off than the first ones. Whether it is audible belongs to M5, not here.
- **Time.** An 8-second loop renders in about 56 ms on one thread, shorter than the 150 ms debounce the M5 spec already puts before each render, so a synced Pad falls back to unstretched audio only briefly after a tempo change. Only Chops are stretched in M5, and a Chop is usually shorter than this loop.

## Caveats

- `exact()` allocates (configure, pre-roll buffers). That is fine for ADR-0007, which renders off the audio thread; the audio thread only ever reads the cached result.
- The spike uses `presetDefault` (120 ms blocks, 30 ms interval). `presetCheaper` and custom block sizes, and the pitch-shift path M5 needs for tune, were not measured.
- The library is header-only C++: the build cost is one translation unit, and nothing needs CMake.

## Go/no-go for ADR-0007

**Go.** Signalsmith Stretch, pinned and built from source through the `cc` crate, compiles on the GitHub macOS runner with no extra setup, stretches a 4-bar 120 BPM loop to 100 BPM in 56 ms, and returns exactly the requested 460 800 frames (error 0). ADR-0007 stands as written: prerender off the audio thread with Signalsmith Stretch through FFI. For M5, `s4mpler-stretch` should vendor the same two pinned repositories, wrap `exact()` behind a safe Rust function, seed the stretcher for deterministic renders, and delete this spike and its CI job.
