//! One Song Entry of the Song strip (`design/components/SongEntryBlock.md`).

use egui::{
    Align2, Color32, Id, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, Widget,
    WidgetInfo, pos2, vec2,
};

use crate::active_kit;
use crate::choice::paint_focus;
use crate::tokens::{TypeStyle, tokens};
use crate::widgets::{corner, one_line};

/// Everything a SongEntryBlock shows. `s4mpler-ui` knows no Project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SongEntryState {
    /// The entry's place in the Song, from 1.
    pub number: usize,
    /// The name of its Pattern.
    pub name: String,
    /// The place of its Pattern in the Pattern list, from 1.
    pub pattern: usize,
    /// How many times the Pattern repeats.
    pub repeats: u8,
    /// The entry is the selected one.
    pub selected: bool,
    /// The entry plays now.
    pub playing: bool,
}

impl SongEntryState {
    /// The accessible name, e.g. "Song Entry 02, Chorus, P02, ×2, playing".
    fn accessible_name(&self) -> String {
        format!(
            "Song Entry {:02}, {}, P{:02}, ×{}{}",
            self.number,
            self.name,
            self.pattern,
            self.repeats,
            if self.playing { ", playing" } else { "" },
        )
    }
}

/// A block of the Song strip, `song-entry-w` wide; a click selects the Song Entry.
pub struct SongEntryBlock<'a> {
    id: Id,
    state: &'a SongEntryState,
}

impl<'a> SongEntryBlock<'a> {
    /// A block showing `state`. `id` stays with the Song Entry, also when it moves, so the
    /// keyboard focus does too.
    #[must_use]
    pub fn new(id: Id, state: &'a SongEntryState) -> Self {
        Self { id, state }
    }

    /// The height of every block.
    #[must_use]
    pub fn height() -> f32 {
        let tokens = tokens();
        2.0 * tokens.space.s1 + tokens.text.body.line_height + tokens.text.value_sm.line_height
    }
}

impl Widget for SongEntryBlock<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let Self { id, state } = self;
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let colors = &kit.colors;
        let (space, text) = (&tokens.space, &tokens.text);
        let (_, rect) = ui.allocate_space(vec2(tokens.component.song_entry_w, Self::height()));
        let response = ui.interact(rect, id, Sense::click());

        if ui.is_rect_visible(rect) {
            let layout = |text: &str, style: TypeStyle, color: Color32, width: f32| {
                ui.fonts_mut(|fonts| fonts.layout_job(one_line(style.job(text, color), width)))
            };
            let middle = rect.center().y;
            let led = Rect::from_center_size(
                pos2(rect.left() + space.s2 + tokens.size.led / 2.0, middle),
                Vec2::splat(tokens.size.led),
            );
            let number = format!("{:02}", state.number);
            let number = layout(&number, text.value_sm, colors.text_3, f32::INFINITY);
            let number_at = Align2::LEFT_CENTER
                .anchor_size(pos2(led.right() + space.s1, middle), number.size());
            let repeats = format!("×{}", state.repeats);
            let repeats = layout(&repeats, text.value, colors.text, f32::INFINITY);
            let repeats_at = Align2::RIGHT_CENTER
                .anchor_size(pos2(rect.right() - space.s2, middle), repeats.size());
            // The name and the Pattern's number, between the two.
            let left = number_at.right() + space.s2;
            let width = repeats_at.left() - space.s1 - left;
            let name = layout(&state.name, text.body, colors.text, width);
            let pattern = format!("P{:02}", state.pattern);
            let pattern = layout(&pattern, text.value_sm, colors.text_3, width);

            let fill = if response.is_pointer_button_down_on() {
                colors.line
            } else {
                colors.raised
            };
            let border = if state.selected {
                colors.text
            } else if response.hovered() {
                colors.text_3
            } else {
                colors.line
            };
            let light = if state.playing {
                kit.lights.on
            } else {
                kit.lights.off
            };
            let painter = ui.painter();
            let stroke = Stroke::new(tokens.size.stroke, border);
            let radius = corner(tokens.radius.r1);
            painter.rect(rect, radius, fill, stroke, StrokeKind::Inside);
            painter.rect_filled(led, corner(tokens.radius.r0), light);
            painter.galley(number_at.min, number, colors.text_3);
            painter.galley(repeats_at.min, repeats, colors.text);
            let name_at = pos2(left, rect.top() + space.s1);
            painter.galley(name_at, name, colors.text);
            let pattern_at = name_at + vec2(0.0, text.body.line_height);
            painter.galley(pattern_at, pattern, colors.text_3);
            paint_focus(ui, rect, &response, &kit, tokens);
        }
        response.widget_info(|| {
            let name = state.accessible_name();
            WidgetInfo::selected(Role::ListBoxOption, true, state.selected, name)
        });
        response
    }
}
