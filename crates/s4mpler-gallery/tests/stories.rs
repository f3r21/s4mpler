//! Seam 5 of ADR-0010: every gallery story rendered by egui_kittest.

use std::collections::BTreeSet;

use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::{Harness, SnapshotResults};
use s4mpler_gallery::{Interaction, Story, StoryInput, stories};
use s4mpler_ui::Kit;

const INSTRUMENT: &str = include_str!("../../../design/kits/instrument/kit.json");
const KIT_SWAP: &str = include_str!("kits/kit-swap/kit.json");

/// The margin egui_kittest's `build_ui` leaves around the UI on every side.
const HARNESS_MARGIN: f32 = 8.0;

/// The size of the harness for `story`: its canvas, which the gallery gives it, and
/// egui_kittest's margin around it.
fn harness_size(story: &Story) -> egui::Vec2 {
    story.size() + egui::Vec2::splat(2.0 * HARNESS_MARGIN)
}

/// `story` as the gallery shows it, with `kit` made active before the first frame.
fn render_story(story: &Story, kit: Kit) -> Harness<'static> {
    let interaction = story.interaction();
    let story = story.clone();
    let mut harness = Harness::builder()
        .with_size(harness_size(&story))
        .wgpu()
        .with_render_cursor(false)
        .with_context_setup(move |ctx| {
            s4mpler_ui::install(ctx);
            s4mpler_ui::set_kit(ctx, kit);
        })
        .build_ui(move |ui| {
            // The Kit's ground under egui_kittest's margin too, as around the canvas
            // in the gallery.
            let screen = ui.ctx().content_rect();
            let ground = s4mpler_ui::active_kit(ui.ctx()).colors.ground;
            ui.painter()
                .with_clip_rect(screen)
                .rect_filled(screen, 0.0, ground);
            story.show(ui);
        });
    harness.run();
    if let Some((interaction, target)) = interaction {
        let node = harness.get_by_label(&target);
        let centre = node.rect().center();
        match interaction {
            Interaction::None => {}
            Interaction::Hover => node.hover(),
            Interaction::Press => {
                node.hover();
                harness.event(egui::Event::PointerButton {
                    pos: centre,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            Interaction::Focus => node.focus(),
        }
        harness.run();
    }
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

/// The colour of every vertex `story` paints with the Instrument Kit. It tessellates the
/// frame without a GPU, so it runs where wgpu has no adapter.
fn painted_colors(story: &Story) -> BTreeSet<[u8; 3]> {
    let story = story.clone();
    let mut harness = Harness::builder()
        .with_size(story.size())
        .with_context_setup(s4mpler_ui::install)
        .build_ui(move |ui| story.show(ui));
    harness.run();
    let output = harness.output().clone();
    harness
        .ctx
        .tessellate(output.shapes, output.pixels_per_point)
        .into_iter()
        .filter_map(|clipped| match clipped.primitive {
            eframe::egui::epaint::Primitive::Mesh(mesh) => Some(mesh),
            _ => None,
        })
        .flat_map(|mesh| mesh.vertices)
        .filter(|vertex| vertex.color.a() == u8::MAX)
        .map(|vertex| [vertex.color.r(), vertex.color.g(), vertex.color.b()])
        .collect()
}

/// The Kit's ground covers every pixel of every story's picture, the margin
/// egui_kittest leaves around it included: none is see-through (white in a viewer).
#[test]
fn every_story_is_opaque_to_its_edges() {
    let mut see_through = Vec::new();
    for story in stories() {
        let mut harness = render_story(&story, Kit::instrument());
        let image = harness.render().expect("the story renders");
        let count = image.pixels().filter(|pixel| pixel.0[3] < u8::MAX).count();
        if count > 0 {
            see_through.push((story.name, count));
        }
    }
    assert!(
        see_through.is_empty(),
        "stories with see-through pixels: {see_through:?}"
    );
}

/// `story` laid out without a GPU, in the harness `render_story` uses.
fn lay_out(story: &Story) -> Harness<'static> {
    let s = story.clone();
    let mut harness = Harness::builder()
        .with_size(harness_size(story))
        .with_context_setup(s4mpler_ui::install)
        .build_ui(move |ui| s.show(ui));
    harness.run();
    harness
}

fn story_named(name: &str) -> Story {
    stories()
        .into_iter()
        .find(|story| story.name == name)
        .expect("the story exists")
}

/// The KeyLegend story shows every key of the Chop View's shortcut bar.
#[test]
fn the_key_legend_story_shows_every_key() {
    let story = story_named("key_legend");
    let harness = lay_out(&story);
    let canvas =
        egui::Rect::from_min_size(egui::pos2(HARNESS_MARGIN, HARNESS_MARGIN), story.size());
    let StoryInput::KeyLegend(keys) = &story.input else {
        panic!("key_legend is a KeyLegend story");
    };
    for (cap, action) in keys {
        let label = format!("{cap} {action}");
        let rect = harness.get_by_label(&label).rect();
        assert!(
            canvas.contains_rect(rect),
            "{label} at {rect:?} lies inside the story's canvas {canvas:?}"
        );
    }
}

/// Every rectangle the last frame of `harness` strokes: the stroke's colour and the
/// rectangle.
fn strokes(harness: &Harness<'_>) -> Vec<(egui::Color32, egui::Rect)> {
    rects(harness)
        .filter(|rect| rect.stroke.width > 0.0)
        .map(|rect| (rect.stroke.color, rect.rect))
        .collect()
}

/// The colours the last frame of `harness` fills exactly `rect` with.
fn fills(harness: &Harness<'_>, rect: egui::Rect) -> Vec<egui::Color32> {
    rects(harness)
        .filter(|shape| shape.rect == rect && shape.fill.a() > 0)
        .map(|shape| shape.fill)
        .collect()
}

fn rects<'a>(harness: &'a Harness<'_>) -> impl Iterator<Item = &'a egui::epaint::RectShape> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => Some(rect),
            _ => None,
        })
}

/// Every story given keyboard focus shows it: focus lands on the widget named, which
/// then paints more than at rest.
#[test]
fn every_focused_story_paints_its_focus() {
    let mut checked = 0;
    for story in stories() {
        let Some((Interaction::Focus, target)) = story.interaction() else {
            continue;
        };
        let mut harness = lay_out(&story);
        let at_rest = strokes(&harness);
        harness.get_by_label(&target).focus();
        harness.run();
        assert!(
            harness.get_by_label(&target).is_focused(),
            "{}: {target} takes the focus",
            story.name
        );
        let focused = strokes(&harness);
        assert!(
            focused
                .iter()
                .any(|(stroke, rect)| !at_rest.contains(&(*stroke, *rect))
                    && !fills(&harness, *rect).contains(stroke)),
            "{}: a ring is drawn in another colour than what is under it",
            story.name
        );
        checked += 1;
    }
    assert!(checked >= 12, "every focused story is checked: {checked}");
}

/// In the Sources list's width, the shown Source's name and details are not elided
/// (`design/components/SourceItem.md`).
#[test]
fn the_shown_source_item_story_shows_its_details_whole() {
    let mut harness = lay_out(&story_named("source_item_shown"));
    harness.run();
    let elided: Vec<String> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.elided => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    assert!(elided.is_empty(), "elided: {elided:?}");
}

/// A Pad's text ends in "…" rather than running past the Pad: every vertex of a Pad
/// story lies inside the Pad, which fills the story canvas less its `space-4` padding.
#[test]
fn pad_text_stays_inside_the_pad() {
    let padding = s4mpler_ui::tokens().space.s4;
    let ground = Kit::instrument().colors.ground;
    let mut checked = 0;
    for story in stories() {
        let StoryInput::Pad(..) = &story.input else {
            continue;
        };
        let story_size = story.size();
        let s = story.clone();
        let mut harness = Harness::builder()
            .with_size(story_size)
            .with_context_setup(s4mpler_ui::install)
            .build_ui(move |ui| s.show(ui));
        harness.run();
        let output = harness.output().clone();
        let right = story_size.x - padding;
        let outside: Vec<f32> = harness
            .ctx
            .tessellate(output.shapes, output.pixels_per_point)
            .into_iter()
            .filter_map(|clipped| match clipped.primitive {
                eframe::egui::epaint::Primitive::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .flat_map(|mesh| mesh.vertices)
            // The story's own background fills the whole canvas.
            .filter(|vertex| vertex.color != ground && vertex.color.a() > 0)
            .map(|vertex| vertex.pos.x)
            .filter(|&x| x > right + 0.5)
            .collect();
        assert!(
            outside.is_empty(),
            "{}: paints right of the Pad's edge at {right}: {outside:?}",
            story.name
        );
        checked += 1;
    }
    assert!(checked >= 16, "every Pad story is checked");
}

/// `pad-NN` and `pad-NN-dim` of the Instrument Kit for `position` (1 to 16), read from
/// the Kit file's text rather than through the Kit loader.
fn instrument_pad_tones(position: u8) -> ([u8; 3], [u8; 3]) {
    let json: serde_json::Value = serde_json::from_str(INSTRUMENT).expect("valid JSON");
    let tone = |tone: &str| {
        let hex = json["padPalette"][tone][usize::from(position - 1)]
            .as_str()
            .expect("16 colours per tone");
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex colour");
        [channel(1), channel(3), channel(5)]
    };
    (tone("bright"), tone("dim"))
}

#[test]
fn m1_ac_28_a_pads_chop_takes_the_bright_tone_only_when_selected() {
    let mut checked = 0;
    for story in stories() {
        let StoryInput::Pad(state, _) = &story.input else {
            continue;
        };
        if state.chop.is_none() || state.source_missing {
            continue;
        }
        let (bright, dim) = instrument_pad_tones(state.position.number());
        let painted = painted_colors(&story);
        if state.selected {
            assert!(painted.contains(&bright), "{}: paints pad-NN", story.name);
            assert!(!painted.contains(&dim), "{}: paints no -dim", story.name);
        } else {
            assert!(painted.contains(&dim), "{}: paints pad-NN-dim", story.name);
        }
        checked += 1;
    }
    assert!(
        checked >= 4,
        "selected and unselected Pads with Chops are checked"
    );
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
