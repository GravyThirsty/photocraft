//! The Comic Panel tool (#34949): a drag draws a panel (`layer.panel.new`) or, with Cut chosen in the options bar, a
//! line that cuts the panel under it in two (`layer.panel.split`). The cut shows both outlines and the gutter between
//! them before the button is let go. Also the tool's options bar and its section of Properties.

use craft::behavior::kurbo::Point as KPoint;
use craft::behavior::{CancelReason, Cursor, EditEvent, PointerButton};
use craft::draw::geometry::shape::ShapeGeometry;
use craft::draw::ui::shape::VectorMode;
use craft::draw::ui::{ShapeDragEvent, ShapeDragOptions, ShapeDragTool, ShapeKind};
use craft::keymap::Mods;
use craft::ui::buttons::Button;
use craft::ui::canvas::{CanvasTool, ToolAccess, ToolAction, ToolContext, ToolHostResponse, ToolKey, ToolPath, ToolPointer};
use craft::ui::canvas_controls::line_run;
use craft::ui::choice::Segmented;
use craft::ui::contract::{Entry, LabelScheme, Props as _, Show as _, ShowContainer as _, bind_tracked};
use craft::ui::display::Divider;
use craft::ui::form::FieldGroup;
use craft::ui::pickers::Select;
use craft::ui::primitives::{Draw, PaintShape, StrokeWidth};
use craft::ui::sections::Section;
use photocraft_doc::{Color, DocId, Fill, Layer, LayerContent, LayerId, Path};
use photocraft_engine::panel_cmds;
use photocraft_geom::Point;
use serde_json::{Value, json};
use std::ops::RangeInclusive;

use super::{FamilyTool, ToolScope};
use crate::PhotocraftApp;
use crate::canvas::document_display::CanvasHost;
use crate::frame_tool::stroke;
use crate::state::Tool;
use crate::tools::option_cells::number;

/// The gutter widths the options bar takes, in pixels.
const GUTTER: RangeInclusive<f64> = 0.0..=panel_cmds::MAX_GUTTER;
/// The rows and columns Divide takes.
const DIVISIONS: RangeInclusive<f64> = 1.0..=panel_cmds::MAX_DIVISIONS as f64;

/// The Comic Panel tool's drag: a rectangle, or a line while it cuts.
#[derive(Debug, Default)]
pub(crate) struct ComicPanelState {
    drag: ShapeDragTool,
}

/// The tool for one pass.
pub(crate) fn tool<'a>(scope: &'a ToolScope<'a>, state: &'a mut ComicPanelState, _host: CanvasHost) -> FamilyTool<'a> {
    let kind = if scope.with_app(|app| app.ui.tool_options.comic_panel_cut) { ShapeKind::Line } else { ShapeKind::Rectangle };
    // A path's rules, so a click within the press slop makes nothing, as for the Frame tool.
    state.drag.options(ShapeDragOptions::new(kind).mode(VectorMode::Path));
    Box::new(ComicPanelTool { scope, state })
}

/// Draws or cuts the panel of each drag that ended this pass.
pub(crate) fn drain(app: &mut PhotocraftApp, state: &mut ComicPanelState, _response: &ToolHostResponse) {
    for event in state.drag.take_events() {
        let ShapeDragEvent::Draw(EditEvent::Commit { after, .. }) = event else { continue };
        let result = match after {
            ShapeGeometry::Line { from, to, .. } => cut(app, from, to),
            shape => draw(app, shape.bounds()),
        };
        report(app, result);
    }
}

fn report(app: &mut PhotocraftApp, result: Result<Value, String>) {
    if let Err(e) = result {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

fn draw(app: &mut PhotocraftApp, b: craft::behavior::kurbo::Rect) -> Result<Value, String> {
    let [x0, y0, x1, y1] = [b.x0, b.y0, b.x1, b.y1].map(|v| v.round() as i64);
    if x1 <= x0 || y1 <= y0 {
        return Ok(Value::Null);
    }
    let border = stroke::param(&app.ui.tool_options.comic_panel_border);
    app.run("layer.panel.new", json!({"x": x0, "y": y0, "width": x1 - x0, "height": y1 - y0, "stroke": border}))
}

fn content(app: &PhotocraftApp) -> &'static str {
    if app.ui.tool_options.comic_panel_copy { "copy" } else { "empty" }
}

fn cut(app: &mut PhotocraftApp, from: KPoint, to: KPoint) -> Result<Value, String> {
    let Some(id) = app.session.active().and_then(|st| panel_cmds::panel_at(&st.doc, middle(from, to))) else {
        return Err(tl!("Drag a line across a panel to cut it").into());
    };
    let o = &app.ui.tool_options;
    let params = json!({
        "layer": id.0,
        "from": [from.x, from.y],
        "to": [to.x, to.y],
        "rowGutter": o.comic_panel_row_gutter,
        "columnGutter": o.comic_panel_column_gutter,
        "content": content(app),
    });
    app.run("layer.panel.split", params)
}

/// The point that picks the panel of a cut, so the drag may start and end outside it.
fn middle(from: KPoint, to: KPoint) -> Point {
    let m = from.midpoint(to);
    Point::new(m.x, m.y)
}

/// The outlines the cut from `from` to `to` would leave; `None` when it cuts nothing.
fn preview(app: &PhotocraftApp, from: KPoint, to: KPoint) -> Option<[Path; 2]> {
    let doc = &app.session.active()?.doc;
    let id = panel_cmds::panel_at(doc, middle(from, to))?;
    let path = &doc.layer(id)?.vector_mask.as_ref()?.path;
    let o = &app.ui.tool_options;
    let (rows, columns) = (f64::from(o.comic_panel_row_gutter), f64::from(o.comic_panel_column_gutter));
    panel_cmds::split_outline(path, Point::new(from.x, from.y), Point::new(to.x, to.y), rows, columns).ok()
}

struct ComicPanelTool<'a> {
    scope: &'a ToolScope<'a>,
    state: &'a mut ComicPanelState,
}

impl CanvasTool for ComicPanelTool<'_> {
    fn each_pass(&mut self, cx: &mut ToolContext<'_>) {
        self.state.drag.each_pass(cx);
    }

    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        self.state.drag.press(pointer, cx)
    }

    fn drag(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        self.state.drag.drag(pointer, cx);
    }

    fn release(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        self.state.drag.release(pointer, cx);
    }

    fn cancel(&mut self, reason: CancelReason, cx: &mut ToolContext<'_>) {
        self.state.drag.cancel(reason, cx);
    }

    /// ⌘ is the Move tool's stand-in, as for the Frame tool.
    fn takes(&self, button: PointerButton, mods: Mods) -> bool {
        button == PointerButton::Primary && !mods.cmd
    }

    fn key(&mut self, key: &ToolKey, cx: &mut ToolContext<'_>) -> bool {
        self.state.drag.key(key, cx)
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        self.state.drag.paint(draw, cx);
        let Some(ShapeGeometry::Line { from, to, .. }) = self.state.drag.shape() else { return };
        let (Some(space), Some(style)) = (cx.space(), cx.style()) else { return };
        let Some(parts) = self.scope.with_app(|app| preview(app, *from, *to)) else { return };
        let overlay = &style.tokens.color.overlay;
        for line in parts.iter().flat_map(|part| photocraft_vector::flatten::flatten_path(part, space.view.doc_len(0.25))) {
            let points = line.pts.iter().map(|&(x, y)| space.view.to_screen(KPoint::new(x, y))).collect();
            let (points, closed) = line_run(points, line.closed);
            let shape = if closed { PaintShape::Polygon(points) } else { PaintShape::Path(points) };
            draw.stroke(&shape, StrokeWidth::Thick, style.color(overlay.halo));
            draw.stroke(&shape, StrokeWidth::Medium, style.color(overlay.ghost));
        }
    }

    fn cursor(&self, cx: &ToolContext<'_>) -> Cursor {
        self.state.drag.cursor(cx)
    }

    fn access(&self, cx: &ToolContext<'_>) -> Option<ToolAccess> {
        self.state.drag.access(cx)
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Freehand("the layer.panel.new and layer.panel.split commands take the same box and line as numbers")
    }
}

/// The tool's options: Draw or Cut, then the border of new panels, or the gutters and what a cut's second panel holds.
pub(crate) fn options_bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, tool: Tool) -> bool {
    if tool != Tool::ComicPanel {
        return false;
    }
    let actions = [Entry::new(false, tl!("Draw").to_owned()), Entry::new(true, tl!("Cut").to_owned())];
    Segmented::new(tl!("Action"), bind_tracked!(app.ui.tool_options => comic_panel_cut), &actions).show(ui);
    Divider::vertical().show(ui);
    if app.ui.tool_options.comic_panel_cut {
        cut_cells(app, ui);
        return true;
    }
    let mut border = app.ui.tool_options.comic_panel_border.clone();
    let (change, pick) = border_cells(app, ui, &mut border, "comic-panel-bar");
    if change.is_some() {
        app.ui.tool_options.comic_panel_border = border.clone();
    }
    if pick {
        pick_color(app, border.as_ref(), None);
    }
    true
}

/// The gutters and the contents of the panels a cut or a division adds.
fn cut_cells(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let rows = number(tl!("Row Gutter"), bind_tracked!(app.ui.tool_options => comic_panel_row_gutter), GUTTER)
        .unit("px")
        .tooltip(tl!("Space between panels one above the other"))
        .show(ui);
    let columns = number(tl!("Column Gutter"), bind_tracked!(app.ui.tool_options => comic_panel_column_gutter), GUTTER)
        .unit("px")
        .tooltip(tl!("Space between panels side by side"))
        .show(ui);
    for alert in [rows.out_of_range, columns.out_of_range].into_iter().flatten() {
        crate::tools::option_cells::range_alert(app, ui, &alert);
    }
    let contents = [Entry::new(true, tl!("Copy Layers").to_owned()), Entry::new(false, tl!("Empty").to_owned())];
    Select::new(tl!("New Panel Contents"), bind_tracked!(app.ui.tool_options => comic_panel_copy), &contents)
        .tooltip(tl!("What the added panels start with"))
        .show(ui);
}

/// The border's cells, with a border turned on starting as the default one.
fn border_cells(app: &mut PhotocraftApp, ui: &mut egui::Ui, value: &mut Option<photocraft_doc::ShapeStroke>, key: &str) -> (Option<stroke::Change>, bool) {
    let was_off = value.is_none();
    let out = stroke::cells(app, ui, value, key);
    if was_off && value.is_some() {
        *value = Some(panel_cmds::default_border());
    }
    out
}

/// Opens the Color Picker for the border of `panel`, or of the next panel drawn when `None`.
fn pick_color(app: &mut PhotocraftApp, border: Option<&photocraft_doc::ShapeStroke>, panel: Option<(DocId, LayerId)>) {
    let Some(border) = border else { return };
    let title = crate::color_picker_ui::title_for(tl!("Stroke Color"));
    crate::color_picker_ui::open_for(app, &title, stroke::color_of(border), None, crate::color_picker_ui::PickTarget::PanelBorder { panel });
}

/// Puts a Color Picker color on the border of `panel`, or of the next panel drawn when `None`.
pub(crate) fn confirm_color(app: &mut PhotocraftApp, panel: Option<(DocId, LayerId)>, color: craft::theme::Srgba) -> Result<Value, String> {
    let recolored = |border: Option<photocraft_doc::ShapeStroke>| {
        let border = border.unwrap_or_else(panel_cmds::default_border);
        let alpha = stroke::color_of(&border).a;
        photocraft_doc::ShapeStroke { paint: Fill::Solid(Color::rgba(color.r, color.g, color.b, alpha)), ..border }
    };
    let Some((document, layer)) = panel else {
        let border = recolored(app.ui.tool_options.comic_panel_border.clone());
        app.ui.tool_options.comic_panel_border = Some(border);
        return Ok(Value::Null);
    };
    let st = app.session.active().filter(|st| st.doc.id == document).ok_or("the target document is no longer active")?;
    let border = recolored(border_of(st.doc.layer(layer).ok_or("the target panel no longer exists")?));
    app.run("layer.panel.set", json!({"layer": layer.0, "stroke": stroke::json(&border)}))
}

fn border_of(l: &Layer) -> Option<photocraft_doc::ShapeStroke> {
    match &l.content {
        LayerContent::Group(g) => g.frame_stroke.clone(),
        _ => None,
    }
}

/// The Panel section of Properties, for the panel `layer` is or lies in while the tool is selected: its border, and
/// its division into equal rows and columns.
pub(crate) fn properties(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: &Layer) {
    if app.ui.tool != Tool::ComicPanel {
        return;
    }
    let Some((document, id, mut border, locked)) = app.session.active().and_then(|st| {
        let id = panel_cmds::panel_of(&st.doc, layer.id)?;
        let locks = st.doc.effective_locks(id);
        Some((st.doc.id, id, border_of(st.doc.layer(id)?), locks.all || locks.position))
    }) else {
        return;
    };
    let mut change = None;
    let mut pick = false;
    let mut divide = false;
    Section::fixed(tl!("Panel")).enabled(!locked).show(ui, |ui, _| {
        FieldGroup::new(tl!("Panel")).labels(LabelScheme::Inspector).show(ui, |ui, _| {
            (change, pick) = border_cells(app, ui, &mut border, &format!("panel:{}:border", id.0));
            Divider::horizontal().show(ui);
            let rows = number(tl!("Rows"), bind_tracked!(app.ui.tool_options => comic_panel_rows), DIVISIONS).whole().show(ui);
            let columns = number(tl!("Columns"), bind_tracked!(app.ui.tool_options => comic_panel_columns), DIVISIONS).whole().show(ui);
            for alert in [rows.out_of_range, columns.out_of_range].into_iter().flatten() {
                crate::tools::option_cells::range_alert(app, ui, &alert);
            }
            cut_cells(app, ui);
            let several = app.ui.tool_options.comic_panel_rows * app.ui.tool_options.comic_panel_columns >= 2.0;
            divide = Button::new(tl!("Divide Panel")).enabled(several).show(ui).clicks > 0;
        });
    });
    if change.is_some() {
        let coalesce = change.and_then(|c| c.coalesce);
        let r = app.run("layer.panel.set", json!({"layer": id.0, "stroke": stroke::param(&border), "coalesce": coalesce}));
        report(app, r);
    }
    if pick {
        pick_color(app, border.as_ref(), Some((document, id)));
    }
    if divide {
        let o = &app.ui.tool_options;
        let params = json!({
            "layer": id.0,
            "rows": o.comic_panel_rows as u64,
            "columns": o.comic_panel_columns as u64,
            "rowGutter": o.comic_panel_row_gutter,
            "columnGutter": o.comic_panel_column_gutter,
            "content": content(app),
        });
        let r = app.run("layer.panel.divide", params);
        report(app, r);
    }
}

#[cfg(test)]
#[path = "../../comic_panel_tests.rs"]
mod tests;
