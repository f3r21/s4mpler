# System-audio spike (M0-05), December 2026

Can s4mpler record system audio through cpal from an ad-hoc signed build (ADR-0003, ADR-0004)? This note answers M0-AC-15 of #1 for ticket #6. Facts established from sources are cited; the results under "Observed results" come from the maintainer's run of the prototype on 2026-12-07.

Prototype: `spikes/system-audio/` on branch `m0-05-system-audio-spike` (throwaway, its own Cargo workspace, not part of the release build). `spikes/system-audio/run-spike.sh` builds an ad-hoc signed `.app`, records 8 s three times (first run, second run, run after a rebuild) and writes `results/<timestamp>/summary.md`.

## How cpal records system audio

Facts from the source of cpal 0.18.2, the version `cargo add` resolves for this toolchain:

- There is no separate loopback API. Calling `build_input_stream` on an **output** device records what that device plays: `src/host/coreaudio/macos/device.rs` checks `self.supports_input()` and, when it is false, builds a `LoopbackDevice` and opens an input audio unit on it.
- `LoopbackDevice::from_device` (`src/host/coreaudio/macos/loopback.rs`) creates a Core Audio process tap with `CATapDescription initWithProcesses:andDeviceUID:withStream:` (empty process list with `exclusive = true`, so every process is tapped; `muteBehavior = Unmuted`; private) through `AudioHardwareCreateProcessTap`. It then creates a private aggregate device holding that tap, with tap auto-start and drift compensation on. Dropping the stream destroys both.
- **Pitfall:** if the default output device also has input channels (many USB audio interfaces are a single Core Audio device with inputs and outputs), `supports_input()` is true and cpal opens that device's **input** instead of a tap. A producer with an audio interface as the system output would record the interface's inputs, not system audio, and get no error. M4 has to handle this, for example by creating the tap itself. The prototype logs `supports_input` to show which path it took.
- The stream config comes from the output device (`default_output_config`); cpal applies it to the aggregate device. The prototype logs the sample format, the supported buffer-size range, `Stream::buffer_size()` and the smallest and largest callback buffer it saw.
- cpal's README states "macOS 14.2 (loopback recording requires 14.6+)" for CoreAudio; its CHANGELOG lists loopback support and later fixes (silent capture because tap auto-start was disabled; aggregate-device UID collisions). https://docs.rs/crate/cpal/0.18.2/source/README.md · https://docs.rs/crate/cpal/0.18.2/source/CHANGELOG.md
- Licences on aarch64-apple-darwin: cpal and its macOS dependencies (coreaudio-rs, objc2-*, block2, dispatch2, mach2, dasp_sample, libc, bitflags) are MIT, Apache-2.0, BSD-2-Clause or Zlib, all allowed by ADR-0008. `hound` (Apache-2.0) is used only by the prototype.

## What macOS requires

- Process taps: `AudioHardwareCreateProcessTap` is available from macOS 14.2. https://developer.apple.com/documentation/coreaudio/audiohardwarecreateprocesstap(_:_:)
- Apple's sample "Capturing system audio with Core Audio taps": "To capture audio with a tap, you need to include the `NSAudioCaptureUsageDescription` key in your Info.plist file, along with a message that tells the user why the app is requesting access to capture audio. The first time you start recording from an aggregate device that contains a tap, the system prompts you to grant the app system audio recording permission." https://developer.apple.com/documentation/coreaudio/capturing-system-audio-with-core-audio-taps
- `NSAudioCaptureUsageDescription`: "A message that tells people why your app is requesting access to capture system audio on macOS", available from macOS 14.2. https://developer.apple.com/documentation/bundleresources/information-property-list/nsaudiocaptureusagedescription
- Neither Apple page above names a public API to check or request this permission ahead of time. The third-party sample AudioCap says there is none and uses private TCC API for it, or else lets the prompt appear when recording starts (secondary source). https://github.com/insidegui/AudioCap
- Versions disagree: Apple's docs say 14.2, AudioCap says 14.4, cpal says 14.6. ADR-0004 already requires 14.6, the highest, so the disagreement does not change anything.
- Apple's sample names the Info.plist key and no entitlement.

Consequence for the bundle: s4mpler's Info.plist must declare `NSAudioCaptureUsageDescription` in addition to `NSMicrophoneUsageDescription` (M4 spec, Permissions).

## Permissions and ad-hoc signatures

- Apple TN3127: "Ad hoc signed code … has a DR [designated requirement] but it's tied to that specific version of the code. … If the app accesses the microphone, macOS prompts you to authorize that access. If you tweak the code and run it again, macOS repeats that prompt. Without a DR, macOS can't track this authorization across versions of your app." https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements
- Confirmed locally on the prototype: two builds of the same bundle, ad-hoc signed with `codesign --force --sign -`, have designated requirements `cdhash H"8d8796bf…"` and `cdhash H"514330d6…"`. The designated requirement of an ad-hoc build is its cdhash, so it changes with every rebuild and every release.
- TCC attributes a permission to the responsible process. A bare binary launched from Terminal would make macOS ask on Terminal's behalf, so the prototype is an `.app` launched with `open`, as s4mpler will be.

## Observed results

Run by the maintainer with `spikes/system-audio/run-spike.sh` on 2026-12-07 (16:38 UTC), on a MacBook Air (arm64) with the built-in speakers as the output. Each run recorded for 8 s while audio was playing.

| Question | Result |
|---|---|
| macOS version and build | macOS 27.2.1 (26B131), arm64. Not tested on 14.6. |
| Default output device; `supports_input` | "MacBook Air Speakers" (`BuiltInSpeakerDevice`); `supports_input` false, so cpal took the process-tap path. |
| ≥ 5 s of system audio recorded | Yes, in all three runs: `RESULT: SIGNAL`, 7.97 s (run 1), 7.99 s (run 2), 7.99 s (run 3) at 48 kHz. Non-zero samples 750 329 / 764 928, 550 106 / 766 976 and 481 344 / 766 976; peak 0.389, 0.359, 0.359. |
| Permission prompt on first run: title and text | A system alert with a red record icon badged with a blue hand, a "?" help button, the title "“SystemAudioSpike” would like access to record your system audio.", the body "s4mpler spike: records system audio to test cpal loopback capture." (the bundle's `NSAudioCaptureUsageDescription`) and the buttons "Don't Allow" and "Allow". The wording was taken from the run 3 prompt (screenshot kept by the maintainer); the run 1 prompt was not transcribed but was reported as the same. |
| Prompt accepted or refused | Accepted ("Allow") in runs 1 and 3. "Don't Allow" was not exercised. |
| Run 1 result while the prompt was open (silence, signal or error) | Signal, no error. `build_input_stream` took 2 145 ms on run 1 against 26 ms on run 2, which suggests it waited for the answer before recording; the run delivered 747 callbacks against 749 on the other runs. |
| Prompt after a rebuild (run 3) | Yes, asked again. Build A had cdhash `b42c7d54…`, build B (rebuild) `74160776…`, each the designated requirement. Run 2 (same build A) was not asked. The permission did **not** survive the rebuild. |
| System Settings pane listing the app | Privacy & Security > Screen & System Audio Recording, section "System Audio Recording Only": "SystemAudioSpike" listed and on. One entry, also after the rebuild: the entry persists, but the grant is asked again for the new cdhash. |
| Sample format | `F32` |
| Sample rate, channels | 48 000 Hz, 2 channels (`default_output_config`) |
| Supported buffer-size range | `Range { min: 15, max: 4096 }` frames |
| `Stream::buffer_size()` and callback buffer min/max (frames) | Stream config `BufferSize::Default`; `Stream::buffer_size()` 512; every callback 512 frames (min = max = 512) in all three runs. |
| `tccutil reset AudioCapture <bundle id>` accepted | Run before the test; it reported no prior entry for `io.github.f3r21.s4mpler.spike.systemaudio` (OSStatus -10814), so the run started from a clean state. Whether it clears an existing grant was not tested. |

Timing of `build_input_stream`: 2 145 ms (run 1), 26 ms (run 2), 19 298 ms (run 3). The run 3 figure includes the time the prompt stayed open; it is not the cost of opening a tap.

Limits of this run:

- Only macOS 27.2.1 was tested. ADR-0004's minimum, 14.6, was not; the prompt, its wording and the tap behaviour there are taken from the sources above, not observed.
- The "Don't Allow" path was not exercised, so it is unknown whether a refusal makes cpal return an error, deliver silence, or block.
- One machine, one output device (built-in speakers). The input-capable output device pitfall above was not reproduced.

## Go or no-go for M4

**Go.** cpal 0.18.2 recorded about 8 s of system audio, three times out of three, from an ad-hoc signed `.app` on macOS 27.2.1, after the system audio recording prompt was allowed. Consequences for M4:

1. Nothing in the run ties process taps to a Developer ID: an ad-hoc signed app can be granted the permission.
2. The permission does **not** survive a rebuild, as TN3127 predicts: the rebuilt app was asked again although System Settings kept a single, enabled entry. Every release will ask again. M4-AC-09 (explain a denied permission, open the System Settings pane) becomes a path users meet after every update, not an edge case, and the user-facing docs should say so. Developers rebuilding locally will be asked on every build. Because the entry stays listed and on after an update, a toggle that looks on in System Settings does not prove the current build is allowed.
3. M4 must not rely on cpal when the default output device has inputs (see the pitfall above). Either create the tap and aggregate device in s4mpler, or detect the case and tell the user.
4. The bundle needs `NSAudioCaptureUsageDescription`: its text is the body of the prompt.
5. `build_input_stream` appears to wait while the prompt is open (19 s in run 3), so M4 must not open the system-audio stream on the UI thread, and must test the "Don't Allow" path on a real Mac and on macOS 14.6 before M4 closes.

ScreenCaptureKit audio capture (`SCStreamConfiguration.capturesAudio`, macOS 13+: https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration/capturesaudio) stays the fallback if a later macOS breaks the tap path. It is also a TCC-protected capture, so expect the same ad-hoc signature problem.
