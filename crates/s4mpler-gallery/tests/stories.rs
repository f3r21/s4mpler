//! Seam 5 of ADR-0010: every gallery story rendered by egui_kittest.

use std::collections::BTreeSet;

use egui_kittest::{Harness, SnapshotResults};
use s4mpler_gallery::{STORY_SIZE, Story, stories};
use s4mpler_ui::Kit;

const INSTRUMENT: &str = include_str!("../../../design/kits/instrument/kit.json");
const KIT_SWAP: &str = include_str!("kits/kit-swap/kit.json");

/// `story` as the gallery shows it, with `kit` made active before the first frame.
fn render_story(story: &Story, kit: Kit) -> Harness<'static> {
    let story = story.clone();
    let mut harness = Harness::builder()
        .with_size(STORY_SIZE)
        .wgpu()
        .with_context_setup(move |ctx| {
            s4mpler_ui::install(ctx);
            s4mpler_ui::set_kit(ctx, kit);
        })
        .build_ui(move |ui| story.show(ui));
    harness.run();
    harness
}

fn kit_swap() -> Kit {
    Kit::from_json(KIT_SWAP).expect("kit-swap is a valid Kit")
}

/// Every `#rrggbb` in the Instrument Kit's file, read from the text rather than through
/// the Kit loader under test.
fn instrument_colors() -> BTreeSet<[u8; 3]> {
    let colors: BTreeSet<[u8; 3]> = INSTRUMENT
        .match_indices('#')
        .filter_map(|(at, _)| {
            let hex = INSTRUMENT.get(at + 1..at + 7)?;
            let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
            Some([channel(0)?, channel(2)?, channel(4)?])
        })
        .collect();
    assert!(colors.len() > 30, "the Instrument Kit lists its colours");
    colors
}

/// The opaque pixels of the last frame of `harness` that have a colour of `colors`, as
/// `(x, y, [r, g, b])`, at most `limit` of them.
fn pixels_with_colors(
    harness: &mut Harness<'_>,
    colors: &BTreeSet<[u8; 3]>,
    limit: usize,
) -> Vec<(u32, u32, [u8; 3])> {
    let image = harness.render().expect("the story renders");
    image
        .enumerate_pixels()
        .filter_map(|(x, y, pixel)| {
            let [r, g, b, a] = pixel.0;
            (a == u8::MAX && colors.contains(&[r, g, b])).then_some((x, y, [r, g, b]))
        })
        .take(limit)
        .collect()
}

#[test]
fn every_story_matches_its_approved_snapshot() {
    let mut results = SnapshotResults::new();
    for story in stories() {
        let mut harness = render_story(&story, Kit::instrument());
        results.add(harness.try_snapshot(story.name));
    }
    results.unwrap();
}

#[test]
fn m1_ac_32_no_story_paints_an_instrument_colour_with_kit_swap() {
    let instrument = instrument_colors();
    let mut failures = Vec::new();
    for story in stories() {
        let mut harness = render_story(&story, kit_swap());
        let found = pixels_with_colors(&mut harness, &instrument, 5);
        if !found.is_empty() {
            failures.push((story.name, found));
        }
    }
    assert!(
        failures.is_empty(),
        "stories with Instrument colours under kit-swap, as (x, y, rgb): {failures:?}"
    );
}

#[test]
fn m1_ac_33_every_story_uses_a_new_active_kit_from_the_next_frame() {
    let instrument = instrument_colors();
    for story in stories() {
        let mut harness = render_story(&story, Kit::instrument());
        assert!(
            !pixels_with_colors(&mut harness, &instrument, 1).is_empty(),
            "{}: painted with the Instrument Kit before the swap",
            story.name
        );

        s4mpler_ui::set_kit(&harness.ctx, kit_swap());
        harness.step();

        let found = pixels_with_colors(&mut harness, &instrument, 5);
        assert!(
            found.is_empty(),
            "{}: Instrument colours in the first frame after the swap, as (x, y, rgb): {found:?}",
            story.name
        );
    }
}

/// M1 paints only Instrument's Kit Part variants: a Kit with Instrument's colours and
/// every other variant looks exactly like Instrument.
#[test]
fn other_kit_part_variants_are_painted_as_instruments() {
    let mut json: serde_json::Value = serde_json::from_str(INSTRUMENT).expect("valid JSON");
    let texture = serde_json::json!({
        "source": "generated:grain",
        "params": { "seed": 7 },
        "mode": "tile",
        "scale": 1.0,
        "opacity": 0.5,
        "tint": null
    });
    json["id"] = "variants".into();
    json["shell"]["texture"] = texture.clone();
    json["caps"]["profile"] = "domed".into();
    json["caps"]["material"] = "gloss-plastic".into();
    json["caps"]["travel"] = serde_json::json!({ "depth": 2, "ms": 60 });
    json["caps"]["texture"] = texture.clone();
    json["pads"]["material"] = "translucent-lit".into();
    json["pads"]["texture"] = texture;
    json["pads"]["overrides"] = serde_json::json!({ "A1": { "material": "opaque-rubber" } });
    json["lights"]["shape"] = "round".into();
    json["lights"]["glow"] = serde_json::json!({ "radius": 6, "strength": 0.8 });
    json["lights"]["pulse"]["enabled"] = true.into();
    json["lights"]["decayMs"] = 300.into();
    json["display"]["style"] = "lcd-amber".into();
    let variants = Kit::from_json(&json.to_string()).expect("a Kit with every other variant");
    assert_eq!(
        variants.unpainted_variants().len(),
        13,
        "every variant is kept"
    );

    for story in stories() {
        let instrument = render_story(&story, Kit::instrument())
            .render()
            .expect("renders");
        let painted = render_story(&story, variants.clone())
            .render()
            .expect("renders");
        assert!(instrument == painted, "{}: painted differently", story.name);
    }
}
