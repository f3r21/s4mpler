//! One row of the Project's list of Sources (`design/components/SourceItem.md`).

use egui::{Align2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Widget, WidgetInfo, vec2};

use crate::active_kit;
use crate::choice::paint_focus;
use crate::tokens::tokens;
use crate::widgets::corner;

/// Everything a SourceItem shows. The caller formats the texts; `s4mpler-ui` knows no
/// Project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceItemState {
    /// The Source's file name, e.g. `Strings and keys.aiff`.
    pub name: String,
    /// Length, rate, channels and Chop count, e.g. `3:18.000 · 44.1 kHz · stereo · 6 Chops`;
    /// the reason when the Source is missing.
    pub details: String,
    /// The Chop View shows this Source.
    pub shown: bool,
    /// The Source's file is missing or changed.
    pub missing: bool,
}

impl SourceItemState {
    /// The accessible name: the name and the details, e.g.
    /// "kick.wav, 0:00.500 · 48 kHz · stereo · 0 Chops".
    fn accessible_name(&self) -> String {
        format!("{}, {}", self.name, self.details)
    }
}

/// One row of the Sources list. It fills the available width; a click shows the Source.
pub struct SourceItem<'a> {
    state: &'a SourceItemState,
}

impl<'a> SourceItem<'a> {
    /// A SourceItem showing `state`.
    #[must_use]
    pub fn new(state: &'a SourceItemState) -> Self {
        Self { state }
    }
}

impl Widget for SourceItem<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let colors = &kit.colors;
        let state = self.state;
        let (name_color, details_color) = if state.missing {
            (colors.danger, colors.danger)
        } else {
            (colors.text, colors.text_3)
        };
        let width = ui.available_width();
        let inner_width = width - 2.0 * tokens.space.s3;
        let layout = |text: &str, style: crate::TypeStyle, color| {
            let mut job = style.job(text, color);
            job.wrap.max_width = inner_width;
            job.wrap.max_rows = 1;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let name = layout(&state.name, tokens.text.body, name_color);
        let details = layout(&state.details, tokens.text.value_sm, details_color);
        let height = 2.0 * tokens.space.s2 + name.size().y + tokens.space.s1 + details.size().y;
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());

        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let radius = corner(tokens.radius.r1);
            if state.shown {
                painter.rect(
                    rect,
                    radius,
                    colors.raised,
                    Stroke::new(tokens.size.stroke, colors.edge),
                    StrokeKind::Inside,
                );
            } else if response.hovered() {
                painter.rect_stroke(
                    rect,
                    radius,
                    Stroke::new(tokens.size.stroke, colors.line),
                    StrokeKind::Inside,
                );
            }
            let inner = Rect::from_min_max(
                rect.min + vec2(tokens.space.s3, tokens.space.s2),
                rect.max - vec2(tokens.space.s3, tokens.space.s2),
            );
            let details_top = inner.top() + name.size().y + tokens.space.s1;
            painter.galley(
                Align2::LEFT_TOP
                    .anchor_size(inner.left_top(), name.size())
                    .min,
                name,
                name_color,
            );
            painter.galley(
                egui::pos2(inner.left(), details_top),
                details,
                details_color,
            );
            paint_focus(ui, rect, &response, &kit, tokens);
        }
        response.widget_info(|| {
            WidgetInfo::selected(Role::ListItem, true, state.shown, state.accessible_name())
        });
        response
    }
}
