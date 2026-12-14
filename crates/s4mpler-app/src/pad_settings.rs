//! The Pad Settings of the Play View's right panel: every Pad Setting of the selected Pad in
//! two columns, Level, Pitch and Envelope on the left, Filter, Playback and Sync on the right.

use eframe::egui::{self, Sense, vec2};
use s4mpler_project::{
    Attack, Cents, ChokeGroup, Cutoff, FilterType, Pad, PadId, PadSettings, Pan, Release,
    Resonance, Semitones, TriggerMode, VoiceMode, Volume,
};
use s4mpler_ui::{
    Choice, Fader, KeyCap, Kit, LedToggle, PadTone, Segmented, Unit, active_kit, tokens,
};

use crate::VOLUME_FLOOR;
use crate::pad_area::{key_label, pad_name, pad_position};

/// Draws the Pad Settings of `pad` and lets the user change `settings`. Returns whether a
/// Fader is being dragged: its value is a draft until the drag ends.
pub(crate) fn show(ui: &mut egui::Ui, pad: PadId, settings: &mut PadSettings) -> bool {
    let kit = active_kit(ui.ctx());
    let tokens = tokens();
    let colors = &kit.colors;
    let color = kit.pad_color(pad_position(pad), PadTone::Bright);
    let mut dragging = false;
    let mut fader = |ui: &mut egui::Ui, fader: Fader<'_>| {
        dragging |= ui.add(fader.color(color)).dragged();
    };
    let right = tokens.component.pad_settings_right_w;
    // Never negative, which egui refuses, on a screen narrower than `window-min-w`.
    let left = (ui.available_width() - tokens.space.s4 - right).max(0.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left);
            section(ui, "LEVEL", &kit);
            let mut volume = settings.volume.decibels();
            fader(
                ui,
                Fader::new(
                    "VOLUME",
                    &mut volume,
                    VOLUME_FLOOR..=Volume::MAX.decibels(),
                    Unit::Decibels,
                )
                .silent_at_min()
                .default_value(Volume::default().decibels())
                .step(0.5),
            );
            settings.volume = Volume::new(volume).unwrap_or(settings.volume);
            let mut pan = f32::from(settings.pan.get());
            fader(
                ui,
                whole("PAN", &mut pan, Pan::MIN.get(), Pan::MAX.get(), Unit::Pan),
            );
            settings.pan = Pan::new(to_i8(pan)).unwrap_or(settings.pan);

            section(ui, "PITCH", &kit);
            let mut semitones = f32::from(settings.semitones.get());
            let (low, high) = (Semitones::MIN.get(), Semitones::MAX.get());
            fader(
                ui,
                whole("TUNE", &mut semitones, low, high, Unit::Semitones),
            );
            settings.semitones = Semitones::new(to_i8(semitones)).unwrap_or(settings.semitones);
            let mut cents = f32::from(settings.cents.get());
            let (low, high) = (Cents::MIN.get(), Cents::MAX.get());
            fader(ui, whole("FINE", &mut cents, low, high, Unit::Cents));
            settings.cents = Cents::new(to_i8(cents)).unwrap_or(settings.cents);

            section(ui, "ENVELOPE", &kit);
            let mut attack = settings.attack.get();
            fader(
                ui,
                Fader::new(
                    "ATTACK",
                    &mut attack,
                    Attack::MIN.get()..=Attack::MAX.get(),
                    Unit::Seconds,
                )
                .default_value(Attack::default().get())
                .step(0.01),
            );
            settings.attack = Attack::new(attack).unwrap_or(settings.attack);
            let mut release = settings.release.get();
            fader(
                ui,
                Fader::new(
                    "RELEASE",
                    &mut release,
                    Release::MIN.get()..=Release::MAX.get(),
                    Unit::Seconds,
                )
                .default_value(Release::default().get())
                .step(0.01),
            );
            settings.release = Release::new(release).unwrap_or(settings.release);
        });
        ui.add_space(tokens.space.s4 - ui.spacing().item_spacing.x);
        ui.vertical(|ui| {
            ui.set_width(right);
            section(ui, "FILTER", &kit);
            let filter = &mut settings.filter;
            let mut cutoff = filter.cutoff.get();
            fader(
                ui,
                Fader::new(
                    "CUTOFF",
                    &mut cutoff,
                    Cutoff::MIN.get()..=Cutoff::MAX.get(),
                    Unit::Hertz,
                )
                .log()
                .default_value(Cutoff::default().get()),
            );
            filter.cutoff = Cutoff::new(cutoff).unwrap_or(filter.cutoff);
            let mut resonance = filter.resonance.get();
            fader(
                ui,
                Fader::new(
                    "RESONANCE",
                    &mut resonance,
                    Resonance::MIN.get()..=Resonance::MAX.get(),
                    Unit::Percent,
                )
                .default_value(Resonance::default().get())
                .step(1.0),
            );
            filter.resonance = Resonance::new(resonance).unwrap_or(filter.resonance);
            labelled(ui, "TYPE", &kit, |ui| {
                let choices = [
                    Choice::new(FilterType::Off, "OFF"),
                    Choice::new(FilterType::LowPass, "LOW-PASS"),
                    Choice::new(FilterType::HighPass, "HIGH-PASS"),
                ];
                ui.add(Segmented::new(
                    "Filter type",
                    &mut filter.filter_type,
                    &choices,
                ));
            });

            section(ui, "PLAYBACK", &kit);
            labelled(ui, "TRIGGER", &kit, |ui| {
                let choices = [
                    Choice::new(TriggerMode::OneShot, "ONE-SHOT"),
                    Choice::new(TriggerMode::Gate, "GATE"),
                ];
                ui.add(Segmented::new(
                    "Trigger Mode",
                    &mut settings.trigger_mode,
                    &choices,
                ));
            });
            labelled(ui, "VOICE", &kit, |ui| {
                let choices = [
                    Choice::new(VoiceMode::Mono, "MONO"),
                    Choice::new(VoiceMode::Poly, "POLY"),
                ];
                ui.add(Segmented::new(
                    "Voice Mode",
                    &mut settings.voice_mode,
                    &choices,
                ));
            });
            labelled(ui, "LOOP", &kit, |ui| {
                ui.add(LedToggle::new(&mut settings.looping, "LOOP"));
            });
            labelled(ui, "REVERSE", &kit, |ui| {
                ui.add(LedToggle::new(&mut settings.reverse, "REVERSE"));
            });
            labelled(ui, "CHOKE", &kit, |ui| {
                let choices: Vec<Choice<u8>> = std::iter::once(Choice::new(0, "NONE"))
                    .chain(
                        (1..=ChokeGroup::MAX.get())
                            .map(|group| Choice::number(group, group.to_string())),
                    )
                    .collect();
                let mut group = settings.choke_group.get();
                ui.add(Segmented::new("Choke Group", &mut group, &choices));
                settings.choke_group = ChokeGroup::new(group).unwrap_or(settings.choke_group);
            });

            divider(ui, &kit);
            labelled(ui, "SYNC", &kit, |ui| {
                // Sync to BPM arrives in M5.
                let mut sync = false;
                ui.add(LedToggle::new(&mut sync, "SYNC TO BPM").enabled(false));
                ui.label(tokens.text.label.job("M5", colors.text_4));
            });
        });
    });
    dragging
}

/// A bipolar Fader of whole numbers from `low` to `high`, 0 by default.
fn whole<'a>(name: &'a str, value: &'a mut f32, low: i8, high: i8, unit: Unit) -> Fader<'a> {
    Fader::new(name, value, f32::from(low)..=f32::from(high), unit)
        .bipolar()
        .integer()
        .default_value(0.0)
        .step(1.0)
}

/// A whole-number Fader value as the Pad Setting holds it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "whole-number Faders hold values from −100 to 100"
)]
fn to_i8(value: f32) -> i8 {
    value.round() as i8
}

/// What the panel's title row says of `pad`, holding `content`: its colour, its name and key,
/// and its Chop, `length` long and of the Source named `source`.
pub(crate) fn header(
    ui: &mut egui::Ui,
    pad: PadId,
    content: &Pad,
    length: Option<&str>,
    source: Option<&str>,
) {
    let kit = active_kit(ui.ctx());
    let tokens = tokens();
    let colors = &kit.colors;
    ui.horizontal(|ui| {
        let (swatch, _) =
            ui.allocate_exact_size(egui::Vec2::splat(tokens.size.led), Sense::hover());
        let color = kit.pad_color(pad_position(pad), PadTone::Bright);
        ui.painter().rect_filled(swatch, tokens.radius.r0, color);
        let name = format!("Pad {}", pad_name(pad));
        ui.label(tokens.text.body_strong.job(&name, colors.text));
        ui.add(KeyCap::new(key_label(pad)));
        let chop = match (content.chop, length) {
            (Some(_), Some(length)) => match source {
                Some(source) => format!("Chop {length} · {source}"),
                None => format!("Chop {length}"),
            },
            _ => "Empty".to_owned(),
        };
        ui.add(egui::Label::new(tokens.text.body.job(&chop, colors.text_2)).truncate());
    });
}

/// A section's capitalised label with a divider under it, `space-1` apart and from the
/// section's first row, so the whole panel fits above the shortcut bar.
fn section(ui: &mut egui::Ui, label: &str, kit: &Kit) {
    let tokens = tokens();
    let tight = tokens.space.s1 - ui.spacing().item_spacing.y;
    ui.label(tokens.text.label.job(label, kit.colors.text_4));
    ui.add_space(tight);
    divider(ui, kit);
    ui.add_space(tight);
}

/// A 1 px `line` across the panel.
fn divider(ui: &mut egui::Ui, kit: &Kit) {
    let tokens = tokens();
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), tokens.size.stroke),
        Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, tokens.radius.r0, kit.colors.line);
}

/// A row with `label` in the Fader's label column, then what `add` draws.
fn labelled(ui: &mut egui::Ui, label: &str, kit: &Kit, add: impl FnOnce(&mut egui::Ui)) {
    let tokens = tokens();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(
            vec2(tokens.component.fader_label_w, tokens.size.control_h),
            Sense::hover(),
        );
        let galley =
            ui.fonts_mut(|fonts| fonts.layout_job(tokens.text.label.job(label, kit.colors.text_2)));
        let at = egui::Align2::LEFT_CENTER
            .anchor_size(rect.left_center(), galley.size())
            .min;
        ui.painter().galley(at, galley, kit.colors.text_2);
        ui.add_space(tokens.space.s2 - ui.spacing().item_spacing.x);
        add(ui);
    });
}
