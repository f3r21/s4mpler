//! The min/max peak pyramid of a Source, which every waveform view draws from.

use std::sync::Arc;
use std::sync::mpsc;
use std::thread::JoinHandle;

use crate::SourceAudio;

/// Frames per bucket of the finest level. A view showing fewer frames per column reads
/// the samples themselves.
pub const BUCKET_FRAMES: u64 = 16;

/// The lowest and highest sample, both channels together, of every stretch of
/// [`BUCKET_FRAMES`] frames of a Source, then of every 32, 64, … frames, up to one
/// bucket for the whole Source.
#[derive(Clone, Debug, PartialEq)]
pub struct PeakPyramid {
    /// Level `k` holds buckets of `BUCKET_FRAMES << k` frames: `[lowest, highest]`.
    levels: Vec<Vec<[f32; 2]>>,
}

impl PeakPyramid {
    /// The pyramid of `audio`. Reads every sample once; build it off the UI thread with
    /// [`PeakPyramid::build_in_background`].
    #[must_use]
    pub fn new(audio: &SourceAudio) -> Self {
        let finest: Vec<[f32; 2]> = audio
            .samples
            .chunks(BUCKET_FRAMES as usize * audio.channels)
            .map(|chunk| {
                chunk
                    .iter()
                    .fold([f32::MAX, f32::MIN], |[low, high], &sample| {
                        [low.min(sample), high.max(sample)]
                    })
            })
            .collect();
        let mut levels = vec![finest];
        while let Some(last) = levels.last()
            && last.len() > 1
        {
            let next = last
                .chunks(2)
                .map(|pair| {
                    pair.iter()
                        .fold([f32::MAX, f32::MIN], |[low, high], &[l, h]| {
                            [low.min(l), high.max(h)]
                        })
                })
                .collect();
            levels.push(next);
        }
        Self { levels }
    }

    /// Builds the pyramid of `audio` on a thread of its own and calls `done` there when
    /// it is ready to take from the returned [`PendingPeaks`].
    pub fn build_in_background(
        audio: Arc<SourceAudio>,
        done: impl FnOnce() + Send + 'static,
    ) -> PendingPeaks {
        let (sender, receiver) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            // The receiver may be gone if the Source was removed meanwhile; nothing to do.
            let _ = sender.send(Self::new(&audio));
            done();
        });
        PendingPeaks { receiver, thread }
    }

    /// Fills each of `columns` with the lowest and highest sample of its share of the
    /// frames from `start` to `end` of `audio`, whose pyramid this is, split into
    /// `columns.len()` equal stretches. Each column reads the coarsest level that has at
    /// least one bucket per column, and the samples themselves when a column is narrower
    /// than [`BUCKET_FRAMES`]. A column outside the Source is `[0.0, 0.0]`.
    pub fn peaks(&self, audio: &SourceAudio, start: f64, end: f64, columns: &mut [[f32; 2]]) {
        let count = columns.len();
        if count == 0 {
            return;
        }
        let length = audio.frames().0;
        let per_column = (end - start) / count as f64;
        // The coarsest level whose buckets are no wider than a column.
        let level = (per_column / BUCKET_FRAMES as f64)
            .log2()
            .floor()
            .clamp(-1.0, (self.levels.len() - 1) as f64);
        for (index, column) in columns.iter_mut().enumerate() {
            let from = (start + per_column * index as f64).max(0.0) as u64;
            let to = ((start + per_column * (index + 1) as f64).ceil() as u64)
                .max(from + 1)
                .min(length);
            *column = if from >= to {
                [0.0, 0.0]
            } else if level < 0.0 {
                audio.samples[from as usize * audio.channels..to as usize * audio.channels]
                    .iter()
                    .fold([f32::MAX, f32::MIN], |[low, high], &sample| {
                        [low.min(sample), high.max(sample)]
                    })
            } else {
                let level = level as usize;
                let bucket = BUCKET_FRAMES << level;
                let buckets = &self.levels[level];
                let first = (from / bucket) as usize;
                let last = (to.div_ceil(bucket) as usize).min(buckets.len());
                buckets[first..last.max(first + 1).min(buckets.len())]
                    .iter()
                    .fold([f32::MAX, f32::MIN], |[low, high], &[l, h]| {
                        [low.min(l), high.max(h)]
                    })
            };
        }
    }
}

/// A [`PeakPyramid`] being built in the background.
#[derive(Debug)]
pub struct PendingPeaks {
    receiver: mpsc::Receiver<PeakPyramid>,
    thread: JoinHandle<()>,
}

impl PendingPeaks {
    /// The pyramid, once it is built; `None` until then, and after it was taken.
    #[must_use]
    pub fn try_take(&self) -> Option<PeakPyramid> {
        self.receiver.try_recv().ok()
    }

    /// Whether the thread has ended: `done` has returned, after the pyramid was ready to
    /// take.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }
}
