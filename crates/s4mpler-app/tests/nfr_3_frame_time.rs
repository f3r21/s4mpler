//! NFR-3 as a benchmark with a fixed threshold (M1-AC-27): while a 15-minute Source is
//! shown and playing, building and tessellating one UI frame takes at most 16.7 ms at
//! the 95th percentile.
//!
//! Timing means nothing in a debug build, so the test is ignored by `cargo test`;
//! `cargo xtask ci` runs it with the optimised `benchmark` profile and `--ignored`.

mod support;

use std::time::{Duration, Instant};

use eframe::egui::Key;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use s4mpler_app::SourceAudio;
use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::{
    Bank, Channels, Chop, ContentHash, Edit, OpenProject, PadId, Project, Source, SourceFrames,
    SourceId,
};
use support::{SimulatedDevice, start_app_with_project};

/// NFR-3's budget for the 95th percentile of frame times.
const BUDGET: Duration = Duration::from_micros(16_700);
/// Frames measured.
const FRAMES: usize = 300;
/// The simulated device's rate, also the Source's, so no conversion slows the setup.
const RATE: u32 = 48_000;
/// Device buffers rendered between two UI frames: 128-frame buffers at 48 kHz for
/// about one 60 Hz frame.
const BUFFERS_PER_FRAME: usize = 6;

/// A Project with one 15-minute stereo Source of noise-like material at 48 kHz, cut
/// into 16 Chops on Bank A.
fn fifteen_minute_project() -> (Project, SourceAudio) {
    let frames = 15 * 60 * u64::from(RATE);
    let id = SourceId(0);
    let mut project = OpenProject::new(Project::new());
    project
        .apply(Edit::AddSource(Source {
            id,
            file_name: "fifteen minutes.wav".to_owned(),
            content_hash: ContentHash("generated".to_owned()),
            sample_rate: RATE,
            channels: Channels::Stereo,
            length: SourceFrames(frames),
        }))
        .expect("the Source is new");
    let chop = frames / 64;
    for number in 1..=16_u8 {
        let start = u64::from(number - 1) * 4 * chop;
        let pad = PadId::new(Bank::A, number).expect("1 to 16");
        project
            .apply(Edit::CreateChop {
                chop: Chop {
                    source: id,
                    start: SourceFrames(start),
                    end: SourceFrames(start + chop),
                },
                selected: pad,
                bank: Bank::A,
            })
            .expect("the Pad is empty");
    }
    // A cheap pseudo-random signal under a slow envelope: every column of every view
    // holds different peaks.
    let mut state = 0x2545_f491_u32;
    let audio = (0..frames)
        .map(|frame| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let noise = state as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let envelope = 0.2 + 0.8 * ((frame % u64::from(RATE)) as f32 / RATE as f32);
            [noise * envelope, -noise * envelope]
        })
        .collect();
    let sources = SourceAudio::from([(id, StereoBuffer::new(SampleRate::from_hz(RATE), audio))]);
    (project.project().clone(), sources)
}

#[test]
#[ignore = "benchmark: cargo xtask ci runs it with the benchmark profile"]
fn m1_ac_27_ui_frame_time_with_a_15_minute_source_playing() {
    let device = SimulatedDevice::new();
    let (project, sources) = fifteen_minute_project();
    let mut harness = start_app_with_project(&device, project, sources);
    harness.key_press(Key::Tab);
    harness.run();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !harness.state().waveforms_ready() {
        assert!(Instant::now() < deadline, "the peaks are built within 60 s");
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
    }
    harness.key_press(Key::Space);
    harness.run();

    let mut times = Vec::with_capacity(FRAMES);
    for _ in 0..FRAMES {
        for _ in 0..BUFFERS_PER_FRAME {
            device.render_buffer();
        }
        let started = Instant::now();
        harness.step();
        let output = harness.output().clone();
        let primitives = harness
            .ctx
            .tessellate(output.shapes, output.pixels_per_point);
        times.push(started.elapsed());
        assert!(!primitives.is_empty(), "the frame paints something");
    }
    let playhead = harness
        .get_by_label("Playhead")
        .accesskit_node()
        .value()
        .map(|value| value.to_string());
    assert_ne!(
        playhead.as_deref(),
        Some("0:00.000"),
        "the Source played while the frames were measured"
    );
    times.sort();
    let p95 = times[FRAMES * 95 / 100];
    println!(
        "NFR-3 frame time: median {:?}, p95 {p95:?}, max {:?}",
        times[FRAMES / 2],
        times[FRAMES - 1]
    );
    assert!(
        p95 <= BUDGET,
        "the 95th percentile frame time is {p95:?}, over NFR-3's {BUDGET:?}"
    );
}
