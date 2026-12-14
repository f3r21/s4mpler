//! One row of the Pattern list (`design/components/PatternItem.md`).

use egui::{
    Align2, Color32, Context, Id, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

use crate::active_kit;
use crate::choice::paint_focus;
use crate::tokens::{TypeStyle, tokens};
use crate::typing::{self, Typed, TypingField};
use crate::widgets::{corner, one_line};

/// The tag of a queued Pattern.
const NEXT: &str = "NEXT";

/// Everything a PatternItem shows. The caller formats the texts; `s4mpler-ui` knows no
/// Project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternItemState {
    /// The Pattern's place in the list, from 1.
    pub number: usize,
    /// The Pattern's name.
    pub name: String,
    /// Its Bars and Time Signature, e.g. `2 BARS · 4/4`.
    pub details: String,
    /// The Pattern is the current one.
    pub current: bool,
    /// The Pattern plays now.
    pub playing: bool,
    /// The Pattern is queued: it starts at the end of the pass.
    pub next: bool,
}

impl PatternItemState {
    /// The accessible name, e.g. "Pattern 01, Verse, 2 BARS · 4/4, playing".
    fn accessible_name(&self) -> String {
        format!(
            "Pattern {:02}, {}, {}{}{}",
            self.number,
            self.name,
            self.details,
            if self.playing { ", playing" } else { "" },
            if self.next { ", next" } else { "" },
        )
    }
}

/// What the user did to a PatternItem.
pub struct PatternItemResponse {
    /// The item's response; a click chooses the Pattern.
    pub response: Response,
    /// The name typed and confirmed, trimmed.
    pub renamed: Option<String>,
}

/// One row of the Pattern list. It fills the available width; a click chooses the Pattern.
pub struct PatternItem<'a> {
    id: Id,
    state: &'a PatternItemState,
}

impl<'a> PatternItem<'a> {
    /// A PatternItem showing `state`. `id` stays with the Pattern, also when its place in
    /// the list changes, so keyboard focus and a name being typed do too.
    #[must_use]
    pub fn new(id: Id, state: &'a PatternItemState) -> Self {
        Self { id, state }
    }

    /// Makes the name of the PatternItem of `id` a text field holding `name`, all of it
    /// selected, from the next frame on. The item gets the keyboard focus once Return
    /// confirms if a key began this (`from_key`).
    pub fn begin_rename(ctx: &Context, id: Id, name: &str, from_key: bool) {
        typing::begin(ctx, id, name, false, from_key);
    }

    /// [`PatternItem::begin_rename`] with a name that Return could not confirm. For gallery
    /// stories.
    pub fn begin_invalid_rename(ctx: &Context, id: Id, name: &str) {
        typing::begin(ctx, id, name, true, false);
    }

    /// Draws the item.
    pub fn show(self, ui: &mut Ui) -> PatternItemResponse {
        let Self { id, state } = self;
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let colors = &kit.colors;
        let (space, text) = (&tokens.space, &tokens.text);
        let height = 2.0 * space.s2 + text.body.line_height + text.value_sm.line_height;
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
        let sense = if typing::is_typing(ui.ctx(), id) {
            // The text field stands in for it, so ⇧Tab goes to the control before both.
            Sense::CLICK
        } else {
            Sense::click()
        };
        let response = ui.interact(rect, id, sense);

        let layout = |text: &str, style: TypeStyle, color: Color32, width: f32| {
            ui.fonts_mut(|fonts| fonts.layout_job(one_line(style.job(text, color), width)))
        };
        let middle = rect.center().y;
        let led = Rect::from_center_size(
            pos2(rect.left() + space.s2 + tokens.size.led / 2.0, middle),
            Vec2::splat(tokens.size.led),
        );
        let number = format!("{:02}", state.number);
        let number = layout(&number, text.value, colors.text_3, f32::INFINITY);
        let number_at =
            Align2::LEFT_CENTER.anchor_size(pos2(led.right() + space.s2, middle), number.size());
        let next = state
            .next
            .then(|| layout(NEXT, text.label, colors.text_2, f32::INFINITY));
        let tag = next.as_ref().map(|next| {
            let size = next.size() + vec2(2.0 * space.s1, 0.0);
            Align2::RIGHT_CENTER.anchor_size(pos2(rect.right() - space.s2, middle), size)
        });
        // The name and the details, between the number and the tag or the right edge.
        let left = number_at.right() + space.s3;
        let right = tag.map_or(rect.right(), |tag| tag.left()) - space.s2;
        let name_at = Rect::from_min_size(
            pos2(left, rect.top() + space.s2),
            vec2(right - left, text.body.line_height),
        );

        if ui.is_rect_visible(rect) {
            let name = layout(&state.name, text.body, colors.text, name_at.width());
            let details = layout(
                &state.details,
                text.value_sm,
                colors.text_3,
                name_at.width(),
            );
            let fill = if response.is_pointer_button_down_on() {
                colors.line
            } else {
                colors.raised
            };
            let border = if state.current {
                colors.text
            } else if response.hovered() {
                colors.text_3
            } else {
                colors.line
            };
            let stroke = |color| Stroke::new(tokens.size.stroke, color);
            let radius = corner(tokens.radius.r1);
            let painter = ui.painter();
            painter.rect(rect, radius, fill, stroke(border), StrokeKind::Inside);
            let light = if state.playing {
                kit.lights.on
            } else {
                kit.lights.off
            };
            painter.rect_filled(led, corner(tokens.radius.r0), light);
            painter.galley(number_at.min, number, colors.text_3);
            if !typing::is_typing(ui.ctx(), id) {
                painter.galley(name_at.min, name, colors.text);
            }
            painter.galley(name_at.left_bottom(), details, colors.text_3);
            if let (Some(next), Some(tag)) = (next, tag) {
                painter.rect_stroke(tag, radius, stroke(colors.text_3), StrokeKind::Inside);
                let at = Align2::CENTER_CENTER.anchor_size(tag.center(), next.size());
                painter.galley(at.min, next, colors.text_2);
            }
            paint_focus(ui, rect, &response, &kit, tokens);
        }
        response.widget_info(|| {
            WidgetInfo::selected(Role::ListItem, true, state.current, state.accessible_name())
        });

        let typed = typing::show(
            ui,
            &response,
            TypingField {
                name: "Pattern name",
                rect: name_at,
                style: text.body,
                color: kit.display.ink,
                align: Align2::LEFT_CENTER,
            },
            |ui, invalid| {
                let border = if invalid { colors.danger } else { colors.text };
                ui.painter().rect(
                    name_at.expand2(vec2(space.s1, tokens.size.stroke_strong)),
                    corner(tokens.radius.r1),
                    kit.display.background,
                    Stroke::new(tokens.size.stroke, border),
                    StrokeKind::Inside,
                );
            },
            |text| {
                let name = text.trim();
                (!name.is_empty()).then(|| name.to_owned())
            },
        );
        let renamed = match typed {
            Typed::Confirmed(name) => Some(name),
            Typed::Not | Typed::Typing => None,
        };
        PatternItemResponse { response, renamed }
    }
}
