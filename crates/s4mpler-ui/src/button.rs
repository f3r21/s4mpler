//! A command button that may latch (`design/components/Button.md`).

use egui::{
    Align2, Color32, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, Vec2, Widget,
    WidgetInfo, pos2, vec2,
};

use crate::active_kit;
use crate::choice::{ButtonLook, paint_focus};
use crate::kit::Kit;
use crate::tokens::tokens;
use crate::widgets::{KeyCap, corner};

/// A glyph drawn from simple geometry at the left of a button (`design/README.md`,
/// Iconography).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// A triangle pointing right.
    Play,
    /// A square.
    Stop,
    /// A bar across: zoom out.
    Minus,
    /// A cross of two bars: zoom in.
    Plus,
    /// An arrow pointing left.
    ArrowLeft,
    /// An arrow pointing right.
    ArrowRight,
}

/// A rectangular, capitalised command button (`design/components/Button.md`). Click
/// acts on release.
#[derive(Clone, Debug)]
pub struct Button<'a> {
    label: &'a str,
    show_label: bool,
    glyph: Option<Glyph>,
    shortcut: Option<&'a str>,
    latched: bool,
    danger: bool,
    enabled: bool,
    live: bool,
    min_width: f32,
}

impl<'a> Button<'a> {
    /// A button labelled `label`, in capitals.
    #[must_use]
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            show_label: true,
            glyph: None,
            shortcut: None,
            latched: false,
            danger: false,
            enabled: true,
            live: false,
            min_width: 0.0,
        }
    }

    /// A button that shows only `glyph`; `name` stays its accessible name.
    #[must_use]
    pub fn icon(name: &'a str, glyph: Glyph) -> Self {
        Self {
            show_label: false,
            glyph: Some(glyph),
            ..Self::new(name)
        }
    }

    /// The same button with `glyph` at its left.
    #[must_use]
    pub fn glyph(self, glyph: Glyph) -> Self {
        Self {
            glyph: Some(glyph),
            ..self
        }
    }

    /// The same button showing its shortcut `key` as a KeyCap at its right.
    #[must_use]
    pub fn shortcut(self, key: &'a str) -> Self {
        Self {
            shortcut: Some(key),
            ..self
        }
    }

    /// The same button, latched (on) or not.
    #[must_use]
    pub fn latched(self, latched: bool) -> Self {
        Self { latched, ..self }
    }

    /// The same button for a destructive command: its label in `danger`.
    #[must_use]
    pub fn danger(self) -> Self {
        Self {
            danger: true,
            ..self
        }
    }

    /// The same button, enabled or not.
    #[must_use]
    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    /// The same button while what it controls is happening now: its glyph in `signal`.
    #[must_use]
    pub fn live(self, live: bool) -> Self {
        Self { live, ..self }
    }

    /// The same button at least `width` wide, its content centred: for one whose label
    /// changes, such as Play and Stop, so what is beside it stays in place.
    #[must_use]
    pub fn min_width(self, width: f32) -> Self {
        Self {
            min_width: width,
            ..self
        }
    }

    /// The accessible name: the label, then the shortcut, e.g. "Play, Space".
    fn accessible_name(&self) -> String {
        match self.shortcut {
            Some(key) => format!("{}, {key}", self.label),
            None => self.label.to_owned(),
        }
    }

    fn legend(&self, look: &ButtonLook, kit: &Kit) -> Color32 {
        if self.danger && self.enabled && !self.latched {
            kit.colors.danger
        } else {
            look.legend
        }
    }
}

/// Paints `glyph` filling `rect` in `color`.
fn paint_glyph(ui: &Ui, rect: Rect, glyph: Glyph, color: Color32, radius: f32) {
    match glyph {
        Glyph::Play => {
            let points: Vec<Pos2> = vec![
                rect.left_top(),
                rect.left_bottom(),
                pos2(rect.right(), rect.center().y),
            ];
            ui.painter()
                .add(Shape::convex_polygon(points, color, Stroke::NONE));
        }
        Glyph::Stop => {
            ui.painter()
                .rect_filled(rect.shrink(rect.width() / 8.0), corner(radius), color);
        }
        Glyph::Minus | Glyph::Plus => {
            let bar = tokens().size.stroke_strong;
            let across = Rect::from_center_size(rect.center(), vec2(rect.width(), bar));
            ui.painter().rect_filled(across, corner(radius), color);
            if glyph == Glyph::Plus {
                let up = Rect::from_center_size(rect.center(), vec2(bar, rect.height()));
                ui.painter().rect_filled(up, corner(radius), color);
            }
        }
        Glyph::ArrowLeft | Glyph::ArrowRight => {
            let stroke = Stroke::new(tokens().size.stroke_strong, color);
            let (tail, tip, back) = if glyph == Glyph::ArrowRight {
                (rect.left_center(), rect.right_center(), -1.0)
            } else {
                (rect.right_center(), rect.left_center(), 1.0)
            };
            ui.painter().line_segment([tail, tip], stroke);
            let barb = rect.height() / 3.0;
            let barbs = [-barb, barb].map(|y| tip + vec2(back * barb, y));
            ui.painter()
                .add(Shape::line(vec![barbs[0], tip, barbs[1]], stroke));
        }
    }
}

impl Widget for Button<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let kit = active_kit(ui.ctx());
        let tokens = tokens();
        let gap = tokens.space.s2;
        let glyph_size = tokens.component.button_glyph;
        let label = self.show_label.then(|| {
            ui.fonts_mut(|fonts| {
                fonts.layout_job(tokens.text.label.job(self.label, Color32::PLACEHOLDER))
            })
        });
        let cap = self
            .shortcut
            .map(|key| KeyCap::new(key).layout(ui, &kit, tokens));
        let parts = [
            self.glyph.map(|_| glyph_size),
            label.as_ref().map(|galley| galley.size().x),
            cap.as_ref().map(|(_, size)| size.x),
        ];
        let content: f32 = parts.iter().flatten().sum::<f32>()
            + gap * (parts.iter().flatten().count().saturating_sub(1)) as f32;
        let width = (content + 2.0 * gap)
            .max(tokens.size.control_h)
            .max(self.min_width);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, tokens.size.control_h), sense);
        if ui.is_rect_visible(rect) {
            let look = ButtonLook::of(&kit, &response, self.enabled, self.latched);
            look.paint(ui, rect, tokens);
            let legend = self.legend(&look, &kit);
            let mut x = rect.center().x - content / 2.0;
            if let Some(glyph) = self.glyph {
                let color = if self.live && self.enabled {
                    kit.lights.on
                } else {
                    legend
                };
                let at = Rect::from_center_size(
                    pos2(x + glyph_size / 2.0, rect.center().y),
                    Vec2::splat(glyph_size),
                );
                paint_glyph(ui, at, glyph, color, tokens.radius.r0);
                x += glyph_size + gap;
            }
            if let Some(galley) = label {
                let width = galley.size().x;
                let at = Align2::LEFT_CENTER
                    .anchor_size(pos2(x, rect.center().y), galley.size())
                    .min;
                ui.painter().galley(at, galley, legend);
                x += width + gap;
            }
            if let Some((galley, size)) = cap {
                let at = Align2::LEFT_CENTER.anchor_size(pos2(x, rect.center().y), size);
                KeyCap::paint(ui, at, galley, &kit, tokens);
            }
            paint_focus(ui, rect, &response, &kit, tokens);
        }
        let name = self.accessible_name();
        let latched = self.latched;
        let enabled = self.enabled;
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, enabled, &name);
            if latched {
                info.selected = Some(true);
            }
            info
        });
        response
    }
}
