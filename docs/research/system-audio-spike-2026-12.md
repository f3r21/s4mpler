# System-audio spike (M0-05), December 2026

Can s4mpler record system audio through cpal from an ad-hoc signed build (ADR-0003, ADR-0004)? This note answers M0-AC-15 of #1 for ticket #6. Facts established from sources are cited; results that need a person at the Mac are marked **TODO (observed)** until the maintainer runs the prototype.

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

Run by the maintainer with `spikes/system-audio/run-spike.sh` on a Mac with the built-in output selected.

| Question | Result |
|---|---|
| macOS version and build | TODO (observed) |
| Default output device; `supports_input` | TODO (observed) |
| ≥ 5 s of system audio recorded (run 2: `RESULT: SIGNAL`, recorded seconds) | TODO (observed) |
| Permission prompt on first run: title and text | TODO (observed) |
| Prompt accepted or refused | TODO (observed) |
| Run 1 result while the prompt was open (silence, signal or error) | TODO (observed) |
| Prompt after a rebuild (run 3) | TODO (observed) |
| System Settings pane listing the app | TODO (observed) |
| Sample format | TODO (observed) |
| Sample rate, channels | TODO (observed) |
| Supported buffer-size range | TODO (observed) |
| `Stream::buffer_size()` and callback buffer min/max (frames) | TODO (observed) |
| `tccutil reset AudioCapture <bundle id>` accepted | TODO (observed) |

## Go or no-go for M4

TODO (observed): go or no-go, once the table above is filled in.

Provisional expectation, not observed: **go**, with consequences for M4.

1. cpal's tap path records system audio and the permission can be granted to an ad-hoc signed app. Nothing in Apple's documentation ties process taps to a Developer ID.
2. The permission will **not** survive a rebuild (TN3127; the cdhash requirement above). Every new release asks again. M4-AC-09 (explain a denied permission, open the System Settings pane) becomes a path users meet after every update, not an edge case, and the user-facing docs should say so. Developers rebuilding locally will be asked on every build.
3. M4 must not rely on cpal when the default output device has inputs (see the pitfall above). Either create the tap and aggregate device in s4mpler, or detect the case and tell the user.

If the run shows no-go (no prompt, or silence after Allow), the alternative to evaluate is ScreenCaptureKit audio capture (`SCStreamConfiguration.capturesAudio`, macOS 13+: https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration/capturesaudio). It is also a TCC-protected capture, so expect the same ad-hoc signature problem.
