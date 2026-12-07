# Spec: M6 Master FX

## Problem Statement

Beats need colour and glue: filtering, lo-fi grit, compression, echo and space. Without them the producer has to leave s4mpler to make a beat sound finished.

## Solution

A fixed Master FX chain on the whole mix, in this order: filter → bitcrusher → compressor → delay → reverb. Each effect has an on/off switch and a few controls; the delay can follow the Project Tempo. Settings are saved with the Project and included in Mixdowns and Resamples, not in Stems.

Mockups: the Master FX panel is approved before its UI ticket is cut. Link: _(added when approved)_.

## User Stories

1. As a producer, I want a master filter (low-pass or high-pass) with cutoff and resonance, so that I can do sweeps and builds.
2. As a producer, I want a bitcrusher with bit depth and sample-rate reduction, so that I can make Chops sound lo-fi.
3. As a producer, I want a compressor with threshold, ratio, attack, release and makeup gain, so that the beat sounds glued.
4. As a producer, I want a delay whose time follows the Project Tempo in note values, or is set in milliseconds, with feedback and mix, so that echoes sit in time.
5. As a producer, I want a reverb with size, damping and mix, so that the beat has space.
6. As a producer, I want to switch each effect on and off without clicks, so that I can compare.
7. As a producer, I want effect settings saved in the Project and undoable, so that my sound comes back when I reopen it.
8. As a producer, I want parameter changes to be smooth while playing, so that tweaking makes no zipper noise.

## Implementation Decisions

- All effects are implemented in `s4mpler-engine` in Rust, from public designs: filter as a 12 dB/oct topology-preserving state-variable filter; bitcrusher as bit-depth quantization (1 to 16 bits) plus sample-and-hold rate reduction (engine rate down to 1 kHz); compressor as feed-forward, stereo-linked, peak detector with a 6 dB soft knee; delay as a stereo delay line up to 2 s with a one-pole low-pass in the feedback path; reverb following the public-domain Freeverb design.
- Ranges and defaults: filter LP/HP [LP], cutoff 20 Hz to 20 kHz [20 kHz], resonance 0 to 100% [0]; bitcrusher bits 1 to 16 [16], rate 1 kHz to engine rate [engine rate]; compressor threshold −60 to 0 dB [0], ratio 1:1 to 20:1 [4:1], attack 0.1 to 100 ms [10], release 10 to 1000 ms [100], makeup 0 to 24 dB [0]; delay sync on/off [on], note 1/16, 1/8, 1/8 dotted, 1/4, 1/4 dotted, 1/2 [1/8 dotted] or 1 to 2000 ms [375], feedback 0 to 95% [35%], mix 0 to 100% [25%]; reverb size 0 to 100% [50%], damping 0 to 100% [50%], mix 0 to 100% [20%]. Every effect starts off.
- Filter resonance maps to Q exactly as in the Pad filter (M1 spec).
- Switching an effect on or off crossfades over 10 ms. Continuous parameters are smoothed over 20 ms.
- An effect that is off is bypassed bit-exactly.
- Master FX applies to playback, Mixdowns and Resamples, never to Stems or Chop Files (M3).
- Every change of a Master FX setting is an undoable Project command; continuous drags are merged into one command per gesture.

## Acceptance Criteria

- **M6-AC-01** WHILE an effect is off, THE CHAIN's output SHALL equal its input bit for bit at that effect's position.
- **M6-AC-02** WHEN the filter is low-pass at cutoff f with resonance 0, A SINE at f SHALL be attenuated by 3 dB ± 0.5 dB and a sine at 4f by at least 21 dB.
- **M6-AC-03** WHEN the bitcrusher is at b bits, ITS OUTPUT SHALL take at most 2^b distinct values over a full-scale sweep; WHEN its rate is r, THE OUTPUT SHALL hold each value for engine rate / r samples on average, within 1%.
- **M6-AC-04** WHEN the compressor has threshold T and ratio R and a steady sine sits X dB above T (X ≥ 6), THE OUTPUT level SHALL be T + X/R + makeup, within 0.5 dB, once settled.
- **M6-AC-05** WHILE delay sync is on, THE DELAY TIME SHALL equal the chosen note value at the Project Tempo within one frame, and SHALL follow tempo changes.
- **M6-AC-06** WHEN an impulse enters the delay with feedback g, SUCCESSIVE ECHOES SHALL decay by g each (within 0.5 dB, before the feedback low-pass's effect at high frequencies).
- **M6-AC-07** WHEN an impulse enters the reverb with mix 100%, THE TAIL SHALL decay below −60 dB within a time that grows with size, and the output SHALL contain no NaN or infinity for any setting.
- **M6-AC-08** WHEN an effect is switched on or off, or a parameter jumps between extremes, during playback, THE OUTPUT SHALL show no step larger than the 10 ms crossfade or 20 ms smoothing allows.
- **M6-AC-09** WHILE all effects are on with 64 Voices sounding, RENDERING SHALL meet NFR-2.
- **M6-AC-10** WHEN Master FX settings are changed, undone, redone, saved and loaded, THEY SHALL round-trip exactly, and a continuous drag SHALL undo as one step.
- **M6-AC-11** WHEN a Mixdown or Resample is made, IT SHALL include Master FX, and Stems and Chop Files SHALL NOT.

## Testing Decisions

- Engine offline render (seam 1): every criterion above on generated signals (sines, impulses, sweeps), with expected values from the formulas in this spec.
- Project (seam 3): round trip and undo.
- App with simulated device (seam 4): panel interactions and snapshots for approval.
- Verification ticket: from this spec only: a Pattern with all effects on, tempo change mid-playback, Mixdown versus Stems check, and a stability soak of 10 minutes of offline render with random parameter automation, checking for NaN, infinity and NFR-2.

## Out of Scope

Per-Pad effects and sends, effect reordering, presets, more effect types, sidechain, plugins hosting.

## Further Notes

None.
