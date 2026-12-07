//! App settings: what the user chose in the Settings window, kept in `settings.json`
//! outside any Project (`docs/specs/v1-overview.md`).

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use s4mpler_engine::SampleRate;
use serde::{Deserialize, Serialize};

/// Frames per audio buffer the user can choose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub enum BufferSize {
    /// 64 frames.
    F64,
    /// 128 frames, the default of NFR-1.
    #[default]
    F128,
    /// 256 frames.
    F256,
    /// 512 frames.
    F512,
}

impl BufferSize {
    /// Every choice, smallest first.
    pub const ALL: [Self; 4] = [Self::F64, Self::F128, Self::F256, Self::F512];

    /// The size in frames.
    pub const fn frames(self) -> u32 {
        match self {
            Self::F64 => 64,
            Self::F128 => 128,
            Self::F256 => 256,
            Self::F512 => 512,
        }
    }
}

impl From<BufferSize> for u32 {
    fn from(size: BufferSize) -> Self {
        size.frames()
    }
}

impl TryFrom<u32> for BufferSize {
    type Error = String;

    fn try_from(frames: u32) -> Result<Self, Self::Error> {
        Self::ALL
            .into_iter()
            .find(|size| size.frames() == frames)
            .ok_or_else(|| {
                format!("{frames} is not a buffer size; s4mpler takes 64, 128, 256 or 512")
            })
    }
}

/// The app's audio settings. A device or rate the user hasn't chosen is `None`: the
/// system's default output device, and 48 kHz when the device offers it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// The output device's name.
    pub output_device: Option<String>,
    /// Frames per audio buffer.
    pub buffer_size: BufferSize,
    /// The engine's sample rate in Hz.
    pub sample_rate: Option<u32>,
}

impl Settings {
    /// The chosen sample rate.
    pub fn sample_rate(&self) -> Option<SampleRate> {
        self.sample_rate.map(SampleRate::from_hz)
    }

    /// The settings stored at `path`, or the defaults when there are none or they can't
    /// be read; the reason is logged.
    pub fn load(path: &Path) -> Self {
        let read = std::fs::read_to_string(path)
            .with_context(|| format!("read {}", path.display()))
            .and_then(|json| {
                serde_json::from_str(&json).with_context(|| format!("parse {}", path.display()))
            });
        match read {
            Ok(settings) => settings,
            Err(err) if path.exists() => {
                tracing::warn!("settings reset to the defaults: {err:#}");
                Self::default()
            }
            Err(_) => Self::default(),
        }
    }

    /// Writes the settings to `path`, creating its folder, through a temporary file so a
    /// crash never leaves half a file.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("create {}", folder.display()))?;
        }
        let mut json = serde_json::to_string_pretty(self).context("serialize the settings")?;
        json.push('\n');
        let partial = path.with_extension("json.partial");
        std::fs::write(&partial, json).with_context(|| format!("write {}", partial.display()))?;
        std::fs::rename(&partial, path).with_context(|| format!("replace {}", path.display()))
    }
}

/// Where the app keeps its settings: `~/Library/Application Support/s4mpler/settings.json`;
/// `None` when the home folder is unknown.
pub fn default_path() -> Option<PathBuf> {
    std::env::home_dir().map(|home| {
        home.join("Library/Application Support")
            .join(crate::APP_NAME)
            .join("settings.json")
    })
}
