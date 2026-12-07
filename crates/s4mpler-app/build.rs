//! Writes the generated test sound as `$OUT_DIR/test-sound.wav`, which the app embeds.

use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let sound = s4mpler_engine::test_sound();
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: sound.sample_rate().hz(),
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(out_dir.join("test-sound.wav"), spec)
        .expect("OUT_DIR is writable");
    for frame in sound.frames() {
        for &sample in frame {
            writer.write_sample(sample).expect("write test sound");
        }
    }
    writer.finalize().expect("finalize test sound");
}
