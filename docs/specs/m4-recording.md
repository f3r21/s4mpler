# Spec: M4 Recording

## Problem Statement

Sampling is not only importing files. The producer wants to capture a voice or an instrument through the Mac's input, grab whatever the Mac is playing (a video, a streaming track, another app), and record s4mpler's own output back in to build on it, as on the SP-404 and Koala.

## Solution

Three kinds of Recording, each producing a new Source in the Project: Input Recording from the chosen input device, System Recording of what the Mac plays (macOS 14.6+), and Resample of the app's output after Master FX. Recordings appear in the Source list ready to chop. System Recording follows the M0 system-audio spike (#6), which was a go; its findings are under Further Notes.

Mockups: the Recording controls are approved before UI tickets are cut. Link: _(added when approved)_.

## User Stories

1. As a producer, I want to choose an input device in Settings, so that I record from the right interface or microphone.
2. As a producer, I want to start and stop an Input Recording and get a new Source, so that I can sample my voice or an instrument.
3. As a producer, I want to see the input level while recording, so that I know the signal isn't clipping or silent.
4. As a producer, I want to record what my Mac is playing, so that I can sample from any app.
5. As a producer, I want to Resample the app's output, including Master FX, so that I can build new sounds from my beat.
6. As a producer, I want a Resample to capture both Pad playing and Pattern playback, so that I can resample performances or loops.
7. As a producer, I want a new Recording to open in the Chop View, so that I can chop it straight away.
8. As a producer, I want Recordings to stop on their own at 15 minutes, so that they stay within the Source limit.
9. As a producer, I want a clear explanation and a shortcut to System Settings if macOS denies a permission, so that I can fix it.
10. As a producer, I want a Recording kept even if the app crashes mid-recording, up to the last few seconds, so that I don't lose a take.
11. As a producer, I want recording to be undoable as "add Source", so that a bad take is easy to discard.

## Implementation Decisions

- Recordings are written as 32-bit float stereo WAV at the device rate into the Project's `recordings/` folder while they run (streamed from a lock-free ring buffer by a writer thread), then added as a Source named `Recording N`, N counting up per Project.
- A mono input is recorded on both channels.
- Input Recording uses the input device chosen in Settings (default: the system default input).
- System Recording uses cpal's loopback capture on macOS 14.6+, within the limits the M0 spike found (Further Notes).
- Resample taps the engine's master output after Master FX; the tap is part of the engine's real-time path and follows ADR-0005.
- Only one Recording runs at a time. Each kind has a start/stop control; there is no keyboard shortcut in v1 beyond what the mockup defines.
- Level meter: peak, with clip indication over −0.1 dBFS, refreshed at UI frame rate.
- Recording stops by itself at 15 minutes and tells the user.
- Saving a Project deletes files in `recordings/` that no Source references.
- The WAV header is updated every 2 s while recording, so a crash leaves a readable file; reopening the Project offers to add an orphaned recording file as a Source.
- Permissions: the bundle declares `NSMicrophoneUsageDescription` and, for System Recording, `NSAudioCaptureUsageDescription`. If a permission is denied, the app explains which setting to change and opens the matching System Settings pane.

## Acceptance Criteria

- **M4-AC-01** WHEN an Input Recording is started and stopped, THE APP SHALL add a Source named `Recording N` whose audio equals what the input device delivered between start and stop, within one buffer at each end.
- **M4-AC-02** WHEN the input device is mono, THE RECORDING SHALL hold the same signal on both channels.
- **M4-AC-03** WHEN a Resample is started and stopped while a Pattern plays, THE NEW SOURCE SHALL equal the engine's master output after Master FX over the same frames.
- **M4-AC-04** WHEN a System Recording is started and stopped on macOS 14.6+, THE APP SHALL add a Source holding the system audio of that period.
- **M4-AC-05** WHILE recording, THE APP SHALL show a peak meter and SHALL mark clipping when the peak exceeds −0.1 dBFS.
- **M4-AC-06** WHEN a Recording reaches 15 minutes, THE APP SHALL stop it, keep it, and tell the user.
- **M4-AC-07** WHILE a Recording runs, THE FILE on disk SHALL be a valid WAV readable up to at most 2 s before the current moment.
- **M4-AC-08** WHEN a Project with an orphaned recording file in `recordings/` is opened, THE APP SHALL offer to add it as a Source.
- **M4-AC-09** IF macOS denies microphone or system-audio permission, THEN THE APP SHALL show which permission is missing and offer to open the matching System Settings pane.
- **M4-AC-10** WHEN a finished Recording is undone, THE SOURCE SHALL leave the Project; the file SHALL stay in `recordings/` until the Project is saved without it.
- **M4-AC-11** WHILE a Recording runs, A SECOND Recording SHALL NOT start.
- **M4-AC-12** WHILE recording at a 128-frame buffer, THE ENGINE SHALL meet NFR-2, and no captured frame SHALL be dropped.

## Testing Decisions

- App with simulated device (seam 4): the custom cpal host feeds generated input (sine sweeps with markers) and checks the recorded Source frame for frame; Resample checked against offline render; permission-denied paths simulated by the host returning the matching errors.
- Engine offline render (seam 1): the Resample tap equals the master output.
- Project (seam 3): Recordings round-trip through save/load; orphan recovery.
- System Recording with real hardware and real permissions cannot run in CI; it is covered by the M0 spike's run (Further Notes) and by the simulated host. The maintainer's manual check is not a gate.
- Verification ticket: from this spec only: record a simulated input, chop it, play it in a Pattern, Resample the Pattern with Master FX, and compare the Resample with an offline render.

## Out of Scope

Choosing input channels on multi-channel interfaces, monitoring input through the app, recording into Patterns (Overdub is M2), punch-in, trimming silence automatically.

## Further Notes

### System-audio spike (M0-05, #6)

Go: cpal 0.18.2 recorded about 8 s of system audio three times out of three from an ad-hoc signed `.app` (`spikes/system-audio/`), run by the maintainer on 2026-12-07 on macOS 27.2.1, arm64, with the built-in speakers as the output, after the permission prompt was allowed. What M4 needs from it:

- **How cpal does it.** There is no separate loopback API: `build_input_stream` on an *output* device creates a Core Audio process tap on every process (unmuted, private) and a private aggregate device holding it; dropping the stream destroys both. The stream takes the output device's config: `F32`, 48 000 Hz, 2 channels, 512-frame callbacks on that machine.
- **Output devices with inputs.** If the default output device also has input channels (many USB audio interfaces are one Core Audio device with both), cpal opens that device's *input* instead of a tap and returns no error. M4 must not rely on cpal there: either create the tap and aggregate device in s4mpler, or detect the case and tell the user. Not reproduced in the spike.
- **Permission.** The first recording from a tap asks for system audio recording; the prompt's body is the bundle's `NSAudioCaptureUsageDescription`. The setting lives in System Settings > Privacy & Security > Screen & System Audio Recording, "System Audio Recording Only". Apple names no public API to check or request it ahead of time.
- **Every build asks again.** The grant did not survive a rebuild (ADR-0003): System Settings kept one entry, still on, but the new build was asked again. So M4-AC-09 is a path users meet after every update, the user docs should say so, and a toggle that looks on does not prove the current build is allowed.
- **Opening blocks.** `build_input_stream` appeared to wait while the prompt was open (19 s in one run), so the system-audio stream is never opened on the UI thread.
- **Not yet observed.** Only macOS 27.2.1 was run, not ADR-0004's 14.6, and "Don't Allow" was not tried, so whether a refusal returns an error, delivers silence or blocks is unknown. The spike concluded that M4 must check both on a real Mac before it closes.
- **Fallback.** If a later macOS breaks the tap path, ScreenCaptureKit audio capture (`SCStreamConfiguration.capturesAudio`) is the fallback; it is also a protected capture, so expect the same re-prompting after a rebuild.
