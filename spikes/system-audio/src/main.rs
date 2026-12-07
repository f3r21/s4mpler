//! PROTOTYPE for ticket #6 (M0-05): record system audio through cpal's
//! CoreAudio loopback and log what happened. Throwaway code: it locks and
//! allocates in the audio callback, which the real engine must never do
//! (ADR-0005).
//!
//! Usage: system-audio-spike --out <path-prefix> [--seconds <n>]
//! Writes <path-prefix>.wav and <path-prefix>.log.

use std::{
    fs::File,
    io::Write,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use cpal::{
    FromSample, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

/// Changes the binary (and so its cdhash) between the two builds of the
/// permission-survival test.
const BUILD_NONCE: &str = match option_env!("SPIKE_BUILD_NONCE") {
    Some(nonce) => nonce,
    None => "none",
};

struct Stats {
    callbacks: AtomicU64,
    min_len: AtomicU64,
    max_len: AtomicU64,
    samples: AtomicU64,
    nonzero: AtomicU64,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut out = String::from("system-audio-spike");
    let mut seconds: u64 = 8;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = args.next().expect("--out needs a value"),
            "--seconds" => {
                seconds = args
                    .next()
                    .expect("--seconds needs a value")
                    .parse()
                    .expect("--seconds must be an integer")
            }
            other => panic!("unknown argument {other}"),
        }
    }

    let log_file = Mutex::new(File::create(format!("{out}.log")).expect("create log file"));
    let log = |line: String| {
        println!("{line}");
        writeln!(log_file.lock().unwrap(), "{line}").unwrap();
    };

    log(format!("build_nonce: {BUILD_NONCE}"));
    log(format!("pid: {}", std::process::id()));
    let host = cpal::default_host();
    log(format!("host: {:?}", host.id()));
    let device = host
        .default_output_device()
        .expect("no default output device");
    log(format!("output device id: {:?}", device.id()));
    log(format!(
        "output device description: {:?}",
        device.description()
    ));
    // cpal opens the device's own input instead of a loopback tap when the
    // output device also has input channels (cpal 0.18.2 device.rs).
    let supports_input = device.supports_input();
    log(format!(
        "output device supports_input: {supports_input} (true = cpal records the device's input, NOT system audio)"
    ));
    let supported = device
        .default_output_config()
        .expect("default_output_config");
    log(format!("default_output_config: {supported:?}"));
    log(format!("sample format: {}", supported.sample_format()));
    log(format!(
        "supported buffer size: {:?}",
        supported.buffer_size()
    ));
    let config = supported.config();
    log(format!("stream config: {config:?}"));

    let stats = Arc::new(Stats {
        callbacks: AtomicU64::new(0),
        min_len: AtomicU64::new(u64::MAX),
        max_len: AtomicU64::new(0),
        samples: AtomicU64::new(0),
        nonzero: AtomicU64::new(0),
    });
    let capacity = (seconds as usize + 2) * config.sample_rate as usize * config.channels as usize;
    let recorded = Arc::new(Mutex::new(Vec::<f32>::with_capacity(capacity)));
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));

    let started = Instant::now();
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, &stats, &recorded, &errors),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, &stats, &recorded, &errors),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, &stats, &recorded, &errors),
        other => panic!("sample format {other} not handled by the spike"),
    };
    let stream = match stream {
        Ok(stream) => stream,
        Err(err) => {
            log(format!(
                "RESULT: build_input_stream failed: {err} ({:?})",
                err.kind()
            ));
            std::process::exit(2);
        }
    };
    log(format!(
        "build_input_stream took {} ms",
        started.elapsed().as_millis()
    ));
    log(format!("stream.buffer_size(): {:?}", stream.buffer_size()));
    if let Err(err) = stream.play() {
        log(format!("RESULT: play failed: {err} ({:?})", err.kind()));
        std::process::exit(3);
    }
    log(format!("recording {seconds} s ..."));
    std::thread::sleep(Duration::from_secs(seconds));
    drop(stream);

    let samples = recorded.lock().unwrap();
    let channels = config.channels as u64;
    let frames = samples.len() as u64 / channels;
    let peak = samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
    let callbacks = stats.callbacks.load(Ordering::Relaxed);
    log(format!("callbacks: {callbacks}"));
    log(format!(
        "callback buffer: min {} max {} frames",
        stats.min_len.load(Ordering::Relaxed) / channels,
        stats.max_len.load(Ordering::Relaxed) / channels
    ));
    log(format!(
        "recorded: {frames} frames = {:.2} s at {} Hz",
        frames as f64 / config.sample_rate as f64,
        config.sample_rate
    ));
    log(format!(
        "non-zero samples: {} of {}",
        stats.nonzero.load(Ordering::Relaxed),
        stats.samples.load(Ordering::Relaxed)
    ));
    log(format!("peak: {peak:.4}"));
    for err in errors.lock().unwrap().iter() {
        log(format!("stream error: {err}"));
    }

    let spec = hound::WavSpec {
        channels: config.channels,
        sample_rate: config.sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(format!("{out}.wav"), spec).expect("create wav");
    for &s in samples.iter() {
        writer.write_sample(s).expect("write wav");
    }
    writer.finalize().expect("finalize wav");

    let verdict = if frames == 0 {
        "NO AUDIO CALLBACKS"
    } else if peak == 0.0 {
        "SILENCE (all samples zero: permission missing, or nothing was playing)"
    } else {
        "SIGNAL"
    };
    log(format!("RESULT: {verdict}"));
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    stats: &Arc<Stats>,
    recorded: &Arc<Mutex<Vec<f32>>>,
    errors: &Arc<Mutex<Vec<String>>>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let stats = stats.clone();
    let recorded = recorded.clone();
    let errors = errors.clone();
    device.build_input_stream::<T, _, _>(
        *config,
        move |data: &[T], _| {
            let len = data.len() as u64;
            stats.callbacks.fetch_add(1, Ordering::Relaxed);
            stats.min_len.fetch_min(len, Ordering::Relaxed);
            stats.max_len.fetch_max(len, Ordering::Relaxed);
            stats.samples.fetch_add(len, Ordering::Relaxed);
            let nonzero = data.iter().filter(|s| s.to_sample::<f32>() != 0.0).count();
            stats.nonzero.fetch_add(nonzero as u64, Ordering::Relaxed);
            let mut recorded = recorded.lock().unwrap();
            recorded.extend(data.iter().map(|s| s.to_sample::<f32>()));
        },
        move |err| {
            errors
                .lock()
                .unwrap()
                .push(format!("{err} ({:?})", err.kind()))
        },
        None,
    )
}
