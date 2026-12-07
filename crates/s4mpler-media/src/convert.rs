//! Sample-rate conversion through rubato, cut into segments that convert in parallel,
//! and can start while the rest of a file is still being decoded.
//!
//! rubato's FFT resampler is linear and repeats itself every `from / gcd` input frames
//! (`to / gcd` output frames), so a segment that starts on that period, converted with a
//! margin of audio on each side, gives the same frames as converting the whole channel
//! at once. The margins are thrown away.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler as _};

/// Frames per chunk of the sample-rate converter.
const RESAMPLER_CHUNK_FRAMES: usize = 1024;

/// Input frames of each segment, about: rounded up to a whole conversion period.
const SEGMENT_FRAMES: usize = 1 << 18;

/// Input frames on each side of a segment that are converted with it and thrown away:
/// far longer than the resampler's filter reaches, rounded up to a whole period.
const MARGIN_FRAMES: usize = 1 << 13;

/// How one channel's frames at `from` Hz become frames at `to` Hz, segment by segment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Conversion {
    from: usize,
    to: usize,
    /// Input frames of each segment but the last: a whole number of periods.
    segment: usize,
    /// Input frames converted on each side of a segment and thrown away.
    margin: usize,
}

impl Conversion {
    /// The conversion from `from` Hz to `to` Hz; both are non-zero.
    pub(crate) fn new(from: u32, to: u32) -> Self {
        let (from, to) = (from as usize, to as usize);
        let period = from / gcd(from, to);
        // A rate pair whose period is longer than a segment converts in one piece.
        let segment = SEGMENT_FRAMES.div_ceil(period) * period;
        let margin = MARGIN_FRAMES.div_ceil(period) * period;
        Self {
            from,
            to,
            segment,
            margin,
        }
    }

    /// A resampler for the conversion, for [`Conversion::convert`] to use again and again.
    fn resampler(self) -> Fft<f32> {
        Fft::<f32>::new(
            self.from,
            self.to,
            RESAMPLER_CHUNK_FRAMES,
            1,
            FixedSync::Input,
        )
        .expect("rubato takes any two non-zero rates")
    }

    /// Whether the conversion changes nothing.
    pub(crate) fn is_identity(self) -> bool {
        self.from == self.to
    }

    /// Output frames for `frames` input frames: the length closest to the same duration.
    pub(crate) fn output_len(self, frames: usize) -> usize {
        (frames * self.to + self.from / 2) / self.from
    }

    /// The segments of `frames` input frames, as `[start, end)` ranges.
    pub(crate) fn segments(self, frames: usize) -> impl Iterator<Item = (usize, usize)> {
        (0..frames.div_ceil(self.segment).max(1)).map(move |index| {
            let start = index * self.segment;
            (start, (start + self.segment).min(frames))
        })
    }

    /// The input frames segment `[start, end)` of a channel `frames` long needs: the
    /// segment and its margins.
    pub(crate) fn needed(self, (start, end): (usize, usize), frames: usize) -> (usize, usize) {
        (
            start.saturating_sub(self.margin),
            (end + self.margin).min(frames),
        )
    }

    /// Converts segment `[start, end)` of a channel, given `input`, the channel's frames
    /// from `needed.0` to `needed.1` (see [`Conversion::needed`]). Returns the segment's
    /// output frames, from output frame `start * to / from` on; the last segment's run to
    /// the channel's whole output length.
    pub(crate) fn convert(
        self,
        resampler: &mut Fft<f32>,
        (start, end): (usize, usize),
        (first, _): (usize, usize),
        input: &[f32],
        last: bool,
    ) -> Vec<f32> {
        if input.is_empty() {
            return Vec::new();
        }
        let frames = input.len();
        let adapter =
            InterleavedSlice::new(input, 1, frames).expect("the samples hold whole frames");
        let converted = resampler
            .process_all(&adapter, frames, None)
            .expect("the output buffer is sized by rubato itself")
            .take_data();
        // `start - first` is a whole number of periods, so this is exact.
        let skip = (start - first) * self.to / self.from;
        let segment_out = if last {
            self.output_len(end) - start * self.to / self.from
        } else {
            (end - start) * self.to / self.from
        };
        converted
            .get(skip..)
            .unwrap_or_default()
            .iter()
            .copied()
            .chain(std::iter::repeat(0.0))
            .take(segment_out)
            .collect()
    }
}

/// The greatest common divisor of `a` and `b`.
fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// One segment of one channel to convert.
pub(crate) struct Job {
    pub channel: usize,
    pub segment: (usize, usize),
    pub needed: (usize, usize),
    pub input: Vec<f32>,
    pub last: bool,
}

/// Threads that convert segments as they are handed in, in any order, and a thread that
/// writes each into the stereo frames at the new rate as it is done.
pub(crate) struct Converter {
    conversion: Conversion,
    jobs: Option<mpsc::Sender<Job>>,
    workers: Vec<JoinHandle<()>>,
    collector: JoinHandle<Vec<[f32; 2]>>,
}

impl Converter {
    /// Threads for `conversion` of audio with `channels` channels (1 or 2): one fewer
    /// converting than the machine runs at once, so decoding keeps one.
    pub(crate) fn new(conversion: Conversion, channels: usize) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (done, results) = mpsc::channel::<(usize, usize, Vec<f32>)>();
        let queue = Arc::new(Mutex::new(queue));
        let count = std::thread::available_parallelism()
            .map_or(1, |threads| usize::from(threads).saturating_sub(1).max(1));
        let workers = (0..count)
            .map(|_| {
                let queue = Arc::clone(&queue);
                let done = done.clone();
                std::thread::spawn(move || {
                    let mut resampler = conversion.resampler();
                    loop {
                        // A poisoned lock means another converter thread panicked, which
                        // `finish` reports.
                        let job = match queue.lock() {
                            Ok(queue) => queue.recv(),
                            Err(_) => return,
                        };
                        let Ok(job) = job else { return };
                        let output = conversion.convert(
                            &mut resampler,
                            job.segment,
                            job.needed,
                            &job.input,
                            job.last,
                        );
                        let start = job.segment.0 * conversion.to / conversion.from;
                        if done.send((job.channel, start, output)).is_err() {
                            return;
                        }
                    }
                })
            })
            .collect();
        let collector = std::thread::spawn(move || {
            let mut frames: Vec<[f32; 2]> = Vec::new();
            for (channel, start, output) in results {
                let end = start + output.len();
                if frames.len() < end {
                    frames.resize(end, [0.0, 0.0]);
                }
                for (frame, sample) in frames[start..end].iter_mut().zip(output) {
                    if channels == 1 {
                        *frame = [sample, sample];
                    } else {
                        frame[channel] = sample;
                    }
                }
            }
            frames
        });
        Self {
            conversion,
            jobs: Some(jobs),
            workers,
            collector,
        }
    }

    /// Hands in one segment to convert.
    pub(crate) fn push(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            // The workers only stop once `jobs` is dropped, so this can't fail.
            let _ = jobs.send(job);
        }
    }

    /// Waits for every segment handed in and returns the stereo frames, `frames` long.
    pub(crate) fn finish(mut self, frames: usize) -> Vec<[f32; 2]> {
        drop(self.jobs.take());
        for worker in self.workers.drain(..) {
            if let Err(panic) = worker.join() {
                std::panic::resume_unwind(panic);
            }
        }
        let mut converted = self
            .collector
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        converted.resize(frames, [0.0, 0.0]);
        converted
    }

    /// The conversion the threads do.
    pub(crate) fn conversion(&self) -> Conversion {
        self.conversion
    }
}
