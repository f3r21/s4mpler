//! The SFZ file of a Chop Files Export: one region per Chop File, with its Pad's Pad Settings.

use s4mpler_project::{PadId, PadSettings};

/// The SFZ file of `regions`, each a Pad, its Pad Settings and the name of its Chop File, in
/// the order given: one `<region>` line each.
pub fn sfz_file(regions: impl IntoIterator<Item = (PadId, PadSettings, String)>) -> String {
    let mut file = String::new();
    for (_pad, _settings, sample) in regions {
        file.push_str(&format!("<region> sample={sample}\n"));
    }
    file
}
