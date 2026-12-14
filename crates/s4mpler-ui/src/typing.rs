//! Typing into a widget: the text field that stands in for a Readout's value or a
//! Pattern's name until Return or Tab confirms the text, or Esc or a click elsewhere
//! cancels it.

use egui::text::{CCursor, CCursorRange};
use egui::{Align2, Color32, Context, FocusDirection, Id, Key, Rect, Response, TextEdit, Ui, vec2};

use crate::tokens::TypeStyle;

/// The text being typed into a widget, kept in egui's memory under the widget's id.
#[derive(Clone, Debug, Default)]
struct Typing {
    text: String,
    /// The last confirmed text was refused; the border shows `danger` until the text is
    /// corrected or the edit is cancelled.
    invalid: bool,
    /// The text field has had focus, so losing it now ends the edit.
    focused: bool,
    /// A key began the typing, so focus goes back to the widget when Return confirms.
    from_key: bool,
}

/// The text field of a widget: its accessible name, where it is and how its text looks.
pub(crate) struct TypingField<'a> {
    pub(crate) name: &'a str,
    pub(crate) rect: Rect,
    pub(crate) style: TypeStyle,
    pub(crate) color: Color32,
    pub(crate) align: Align2,
}

/// What [`show`] did this frame.
pub(crate) enum Typed<T> {
    /// The widget is not being typed into.
    Not,
    /// The text field shows.
    Typing,
    /// Return or Tab confirmed this; the text field is gone from the next frame on.
    Confirmed(T),
}

/// The id of the text field the widget of `id` edits in.
fn field_id(id: Id) -> Id {
    id.with("typing")
}

/// Whether the widget of `id` is being typed into.
pub(crate) fn is_typing(ctx: &Context, id: Id) -> bool {
    ctx.data(|data| data.get_temp::<Typing>(id)).is_some()
}

/// Makes the widget of `id` show `text` being typed, all of it selected, from the next
/// frame on; `invalid` marks text that could not be confirmed, and `from_key` gives the
/// widget the focus back once Return confirms. Does nothing while it already edits.
pub(crate) fn begin(ctx: &Context, id: Id, text: &str, invalid: bool, from_key: bool) {
    if is_typing(ctx, id) {
        return;
    }
    let field = field_id(id);
    let mut state = egui::text_edit::TextEditState::default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(0),
        CCursor::new(text.chars().count()),
    )));
    state.store(ctx, field);
    ctx.memory_mut(|memory| memory.request_focus(field));
    let typing = Typing {
        text: text.to_owned(),
        invalid,
        focused: false,
        from_key,
    };
    ctx.data_mut(|data| data.insert_temp(id, typing));
    ctx.request_repaint();
}

/// Draws `field` over the widget of `response` while it is being typed into, on what
/// `paint_box` paints; the latter gets whether the text was refused. `parse` gives the
/// value of a confirmed text, or `None` to refuse it.
pub(crate) fn show<T>(
    ui: &mut Ui,
    response: &Response,
    field: TypingField<'_>,
    paint_box: impl FnOnce(&Ui, bool),
    parse: impl Fn(&str) -> Option<T>,
) -> Typed<T> {
    let id = response.id;
    let Some(mut state) = ui.data(|data| data.get_temp::<Typing>(id)) else {
        return Typed::Not;
    };
    let field_id = field_id(id);
    let mut confirmed = None;
    let mut done = false;
    // Tab confirms as Return does, then moves the focus. Before the text field is
    // drawn, which is when egui moves the focus on from it.
    let tabbed = ui.memory(|memory| memory.has_focus(field_id))
        && ui.input(|input| input.key_pressed(Key::Tab));
    if tabbed {
        confirmed = parse(&state.text);
        done = confirmed.is_some();
        if !done {
            state.invalid = true;
            ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
        }
    }
    paint_box(ui, state.invalid);
    let edit = TextEdit::singleline(&mut state.text)
        .id(field_id)
        .frame(egui::Frame::NONE)
        .font(field.style.font_id())
        .text_color(field.color)
        .align(field.align)
        .desired_width(field.rect.width());
    // A text field is at least as high as a control; in a lower rect it would grow downwards.
    let height = field.rect.height().max(ui.spacing().interact_size.y);
    let room = Rect::from_center_size(field.rect.center(), vec2(field.rect.width(), height));
    let edited = ui.put(room, edit);
    ui.ctx()
        .accesskit_node_builder(field_id, |node| node.set_label(field.name));
    if edited.changed() {
        state.invalid = false;
    }
    if done {
        // Confirmed by Tab.
    } else if edited.has_focus() {
        state.focused = true;
    } else if state.focused {
        if ui.input(|input| input.key_pressed(Key::Enter)) {
            confirmed = parse(&state.text);
            done = confirmed.is_some();
            if !done {
                state.invalid = true;
                ui.memory_mut(|memory| memory.request_focus(field_id));
            } else if state.from_key {
                response.request_focus();
            }
        } else {
            // Esc, or a click elsewhere, cancels.
            done = true;
        }
    }
    ui.data_mut(|data| {
        if done {
            data.remove::<Typing>(id);
        } else {
            data.insert_temp(id, state);
        }
    });
    if done {
        ui.ctx().request_repaint();
    }
    confirmed.map_or(Typed::Typing, Typed::Confirmed)
}
