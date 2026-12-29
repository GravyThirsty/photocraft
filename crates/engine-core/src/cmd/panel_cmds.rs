//! Comic panels (#34949): layer groups that show their layers only inside an outline, with an optional border, and
//! the cuts that split one panel into several with a gutter between them.
//!
//! A panel is an ordinary group with a vector mask (the outline) and `Group::frame_stroke` (the border), so the
//! compositor, the exporters and both file formats need nothing new. Changing a panel changes that outline alone: the
//! layers inside keep their place and their pixels.
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};
use photocraft_color::{BlendMode, Color};
use photocraft_doc::{Document, Fill, Layer, LayerContent, LayerId, Path, ShapeStroke, StrokeAlign, Subpath, VectorMask};
use photocraft_geom::Point;
use photocraft_vector as vector;
use serde_json::{Value, json};

pub mod cut;

/// The border a new panel gets without a `stroke`: its width in pixels.
pub const DEFAULT_BORDER: f32 = 4.0;
/// The widest border, in pixels.
pub const MAX_BORDER: f32 = 1000.0;
/// The widest gutter, in pixels.
pub const MAX_GUTTER: f64 = 10_000.0;
/// The gutter between panels one above the other, when a command names none.
pub const DEFAULT_ROW_GUTTER: f64 = 30.0;
/// The gutter between panels side by side, when a command names none.
pub const DEFAULT_COLUMN_GUTTER: f64 = 15.0;
/// The most rows or columns one division makes.
pub const MAX_DIVISIONS: u64 = 20;

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: "layer.panel".into(), msg: msg.into() }
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or("no document open".into())
}

/// Whether `l` is a panel: a group clipped by a vector mask that is neither a Frame tool frame nor an artboard.
pub fn is_panel(l: &Layer) -> bool {
    matches!(&l.content, LayerContent::Group(g) if g.artboard.is_none()) && l.frame.is_none() && l.vector_mask.as_ref().is_some_and(|m| !m.path.is_empty())
}

/// The innermost panel that is or holds layer `id`.
pub fn panel_of(doc: &Document, id: LayerId) -> Option<LayerId> {
    ancestors(doc, id).rev().find(|l| is_panel(l)).map(|l| l.id)
}

/// The topmost visible panel whose outline holds `at`, the innermost one where panels nest.
pub fn panel_at(doc: &Document, at: Point) -> Option<LayerId> {
    fn find(layers: &[Layer], at: Point) -> Option<LayerId> {
        layers.iter().rev().filter(|l| l.visible).find_map(|l| {
            let own = match &l.vector_mask {
                Some(m) if is_panel(l) => {
                    if !cut::holds(&m.path, at) {
                        return None;
                    }
                    Some(l.id)
                }
                _ => None,
            };
            l.children().and_then(|c| find(c, at)).or(own)
        })
    }
    find(&doc.layers, at)
}

/// Layer `id` and the groups that hold it, outermost first.
fn ancestors(doc: &Document, id: LayerId) -> impl DoubleEndedIterator<Item = &Layer> {
    let path = doc.path_of(id).unwrap_or_default();
    (1..=path.len()).filter_map(move |n| doc.layer_at(path.get(..n)?)).collect::<Vec<_>>().into_iter()
}

/// The default border: solid black inside the outline, so the gutter between two panels is as wide as asked.
pub fn default_border() -> ShapeStroke {
    ShapeStroke { width: DEFAULT_BORDER, align: StrokeAlign::Inside, paint: Fill::Solid(Color::BLACK), ..ShapeStroke::default() }
}

/// `stroke` of `p` over `base`: absent keeps `base`, null is no border.
fn border(p: &Value, base: Option<ShapeStroke>) -> Result<Option<ShapeStroke>> {
    let Some(v) = p.get("stroke") else { return Ok(base) };
    let stroke = crate::vector_cmds::parse_stroke(v, Some(base.unwrap_or_else(default_border)), Color::BLACK).map_err(bad)?;
    if let Some(st) = &stroke {
        st.validate().map_err(|e| bad(e.to_string()))?;
        if !(0.0..=MAX_BORDER).contains(&st.width) {
            return Err(bad("the border must be 0 to 1000 pixels wide"));
        }
    }
    Ok(stroke)
}

/// A panel outline from `path`: one closed contour of some size, inside the coordinate range.
fn outline(path: &Path) -> Result<Path> {
    vector::flatten::validate_path(path).map_err(bad)?;
    let [sub] = path.subpaths.as_slice() else { return Err(bad("a panel has a single outline")) };
    if path.inverted || !sub.closed {
        return Err(bad("a panel needs a closed outline"));
    }
    if !cut::has_area(sub) {
        return Err(bad("the panel is too small"));
    }
    Ok(path.clone())
}

fn rect_param(p: &Value) -> Result<Path> {
    let get = |key: &str| crate::commands::int_i32("layer.panel.new", p, key)?.ok_or_else(|| bad(format!("missing `{key}`")));
    let (x, y, w, h) = (get("x")?, get("y")?, get("width")?, get("height")?);
    if !(1..=300_000).contains(&w) || !(1..=300_000).contains(&h) || x.checked_add(w).is_none() || y.checked_add(h).is_none() {
        return Err(bad("panel sides must be 1..=300000 pixels, within the coordinate range"));
    }
    let (x, y, w, h) = (f64::from(x), f64::from(y), f64::from(w), f64::from(h));
    Ok(Path::new(vec![Subpath::polygon(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])]))
}

fn name_param(p: &Value) -> Result<Option<String>> {
    p.get("name").map(|v| v.as_str().map(str::to_owned).ok_or_else(|| bad("name must be a string"))).transpose()
}

fn set_outline(l: &mut Layer, path: Path) {
    match &mut l.vector_mask {
        Some(m) => m.path = path,
        none => *none = Some(VectorMask::new(path)),
    }
}

fn set_border(l: &mut Layer, stroke: Option<ShapeStroke>) {
    if let LayerContent::Group(g) = &mut l.content {
        g.frame_stroke = stroke;
    }
}

fn border_of(l: &Layer) -> Option<&ShapeStroke> {
    match &l.content {
        LayerContent::Group(g) => g.frame_stroke.as_ref(),
        _ => None,
    }
}

fn describe(doc: &Document, id: LayerId) -> Result<Value> {
    let l = doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    let path = l.vector_mask.as_ref().map(|m| &m.path);
    let bounds = path.and_then(Path::curve_bounds).map(|(x0, y0, x1, y1)| [x0, y0, x1 - x0, y1 - y0]);
    Ok(
        json!({"layer": id.0, "name": l.name, "bounds": bounds, "path": path.map(crate::vector_cmds::path_json), "stroke": border_of(l), "layers": l.children().map_or(0, <[Layer]>::len)}),
    )
}

fn describe_all(s: &Session, ids: &[LayerId]) -> Result<Value> {
    let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
    Ok(json!({"panels": ids.iter().map(|id| describe(doc, *id)).collect::<Result<Vec<_>>>()?}))
}

/// The panel a command works on: the one `layer` names or lies in, else the active layer's.
fn target(s: &Session, p: &Value) -> Result<LayerId> {
    let id = crate::commands::layer_param(s, p)?;
    panel_of(&s.active().ok_or(EngineError::NoDocument)?.doc, id).ok_or_else(|| bad("select a panel"))
}

fn check_lock(doc: &Document, id: LayerId) -> Result<()> {
    let locks = doc.effective_locks(id);
    if locks.all || locks.position { Err(bad("the panel or its containing group is locked")) } else { Ok(()) }
}

fn new_panel(s: &mut Session, p: &Value) -> Result<Value> {
    let path = match p.get("path") {
        None | Some(Value::Null) => rect_param(p)?,
        Some(v) => crate::vector_cmds::parse_path(v).map_err(bad)?,
    };
    let path = outline(&path)?;
    let stroke = border(p, Some(default_border()))?;
    let name = name_param(p)?;
    let id = s.edit("New Panel", |doc, active| {
        let mut l = Layer::group(name.unwrap_or_else(|| doc.next_layer_name("Panel")), vec![]);
        l.blend = BlendMode::Normal;
        set_outline(&mut l, path);
        set_border(&mut l, stroke);
        // Drawn from inside another panel, the new one goes beside it: inside, the other's outline would hide it.
        let outer = active.and_then(|a| ancestors(doc, a).find(|l| is_panel(l)).map(|l| l.id));
        let place = if outer.is_some() { crate::layer_place::Place::Above } else { crate::layer_place::Place::AutoEditable };
        let id = crate::layer_place::insert_new(doc, outer.or(*active), l, place);
        crate::layer_multi_cmds::check_group_depth(doc, "New Panel")?;
        *active = Some(id);
        Ok(id)
    })?;
    crate::layer_multi_cmds::reselect(s, vec![id], Some(id));
    describe(&s.active().ok_or(EngineError::NoDocument)?.doc, id)
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    if !["path", "stroke", "name"].iter().any(|key| p.get(key).is_some()) {
        return Err(bad("supply path, stroke or name"));
    }
    let id = target(s, p)?;
    let path = p.get("path").map(|v| crate::vector_cmds::parse_path(v).map_err(bad).and_then(|path| outline(&path))).transpose()?;
    let name = name_param(p)?;
    s.edit("Panel Properties", |doc, _| {
        check_lock(doc, id)?;
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let stroke = border(p, border_of(l).cloned())?;
        set_border(l, stroke);
        if let Some(path) = path {
            set_outline(l, path);
        }
        if let Some(name) = name {
            l.name = name;
        }
        Ok(())
    })?;
    describe(&s.active().ok_or(EngineError::NoDocument)?.doc, id)
}

fn info(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target(s, p)?;
    describe(&s.active().ok_or(EngineError::NoDocument)?.doc, id)
}

fn gutter(p: &Value, key: &str, default: f64) -> Result<f64> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_f64().filter(|g| (0.0..=MAX_GUTTER).contains(g)).ok_or_else(|| bad(format!("`{key}` must be a number from 0 to {MAX_GUTTER} pixels"))),
    }
}

/// Whether the panels a cut adds start with copies of the layers, so no artwork disappears from the page, or empty.
fn copies_layers(p: &Value) -> Result<bool> {
    match p.get("content").map(Value::as_str) {
        None | Some(Some("copy")) => Ok(true),
        Some(Some("empty")) => Ok(false),
        _ => Err(bad("content must be copy or empty")),
    }
}

/// The two outlines `layer.panel.split` makes of `path` with a cut through `from` and `to`, the upper or left one
/// first. The cut runs across the whole panel, however short the line is.
pub fn split_outline(path: &Path, from: Point, to: Point, row_gutter: f64, column_gutter: f64) -> Result<[Path; 2]> {
    let [sub] = path.subpaths.as_slice() else { return Err(bad("a panel has a single outline")) };
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-6 {
        return Err(bad("the cut needs two different points"));
    }
    // Across the cut, pointing down for a cut nearer the horizontal and right for one nearer the vertical.
    let rows = dx.abs() >= dy.abs();
    let sign = if rows { dx.signum() } else { -dy.signum() };
    let normal = Point::new(-dy / len * sign, dx / len * sign);
    let half = if rows { row_gutter } else { column_gutter } / 2.0;
    let at = |d: f64| Point::new(from.x + normal.x * d, from.y + normal.y * d);
    let first = cut::keep_side(sub, at(-half), Point::new(-normal.x, -normal.y)).map_err(bad)?;
    let second = cut::keep_side(sub, at(half), normal).map_err(bad)?;
    match (first, second) {
        (Some(a), Some(b)) => Ok([rebuilt(path, a), rebuilt(path, b)]),
        _ => Err(bad("the line must cross the panel and leave room for the gutter on both sides")),
    }
}

/// The outlines `layer.panel.divide` makes of `path`, row by row from the top left. Cells of equal size over the
/// panel's bounds, cut to its outline.
pub fn divide_outline(path: &Path, rows: u64, columns: u64, row_gutter: f64, column_gutter: f64) -> Result<Vec<Path>> {
    let [sub] = path.subpaths.as_slice() else { return Err(bad("a panel has a single outline")) };
    let (x0, y0, x1, y1) = path.curve_bounds().ok_or_else(|| bad("the panel has no outline"))?;
    let cell = |span: f64, n: u64, gutter: f64| (span - gutter * (n - 1) as f64) / n as f64;
    let (w, h) = (cell(x1 - x0, columns, column_gutter), cell(y1 - y0, rows, row_gutter));
    if w < 1.0 || h < 1.0 {
        return Err(bad("the panel is too small for that many divisions with these gutters"));
    }
    let too_small = || bad("the panel's shape leaves one of the divisions empty");
    let mut out = Vec::new();
    for r in 0..rows {
        for c in 0..columns {
            let (x, y) = (x0 + (w + column_gutter) * c as f64, y0 + (h + row_gutter) * r as f64);
            let mut piece = sub.clone();
            // Only the inner sides are cut, so the panel's own edge stays exactly as it was.
            let sides = [
                (r > 0, Point::new(x, y), Point::new(0.0, 1.0)),
                (r + 1 < rows, Point::new(x, y + h), Point::new(0.0, -1.0)),
                (c > 0, Point::new(x, y), Point::new(1.0, 0.0)),
                (c + 1 < columns, Point::new(x + w, y), Point::new(-1.0, 0.0)),
            ];
            for (_, at, normal) in sides.into_iter().filter(|side| side.0) {
                piece = cut::keep_side(&piece, at, normal).map_err(bad)?.ok_or_else(too_small)?;
            }
            out.push(rebuilt(path, piece));
        }
    }
    Ok(out)
}

fn rebuilt(path: &Path, sub: Subpath) -> Path {
    Path { subpaths: vec![sub], ..path.clone() }
}

/// Gives panel `id` the first of `outlines` and adds a panel for each of the others, as one history step. The added
/// panels go below it in order, so the Layers panel lists them in reading order and nothing clipped to the panel moves.
fn cut_into(s: &mut Session, id: LayerId, label: &str, outlines: Vec<Path>, copy: bool) -> Result<Value> {
    let ids = s.edit(label, |doc, active| {
        check_lock(doc, id)?;
        let mut outlines = outlines.into_iter();
        let first = outlines.next().ok_or_else(|| bad("nothing to cut"))?;
        let source = doc.layer(id).ok_or(EngineError::NoLayer(id))?.clone();
        set_outline(doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?, first);
        let mut ids = vec![id];
        for path in outlines {
            let mut l = source.duplicate();
            l.name = doc.next_layer_name("Panel");
            set_outline(&mut l, path);
            if !copy && let Some(children) = l.children_mut() {
                children.clear();
            }
            ids.push(l.id);
            let at = doc.path_of(id).ok_or(EngineError::NoLayer(id))?;
            let (&k, parent) = at.split_last().ok_or(EngineError::NoLayer(id))?;
            // `id` moves up by one with each insertion, so `k` less the panels already added is the slot below them all.
            let slot = k + 2 - ids.len();
            let siblings = if parent.is_empty() { Some(&mut *doc.layers) } else { doc.layer_at_mut(parent).and_then(Layer::children_mut) };
            siblings.ok_or(EngineError::NoLayer(id))?.insert(slot, l);
        }
        *active = Some(id);
        Ok(ids)
    })?;
    crate::layer_multi_cmds::reselect(s, vec![id], Some(id));
    describe_all(s, &ids)
}

fn panel_path(s: &Session, id: LayerId) -> Result<Path> {
    let l = s.active().and_then(|st| st.doc.layer(id)).ok_or(EngineError::NoLayer(id))?;
    outline(&l.vector_mask.as_ref().ok_or_else(|| bad("select a panel"))?.path)
}

fn split(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target(s, p)?;
    let point = |key: &str| {
        p.get(key)
            .and_then(Value::as_array)
            .and_then(|a| match a.as_slice() {
                [x, y] => Some(Point::new(x.as_f64()?, y.as_f64()?)),
                _ => None,
            })
            .filter(|q| q.x.abs() <= 600_000.0 && q.y.abs() <= 600_000.0)
            .ok_or_else(|| bad(format!("`{key}` must be a point [x, y]")))
    };
    let (from, to) = (point("from")?, point("to")?);
    let (rows, columns) = (gutter(p, "rowGutter", DEFAULT_ROW_GUTTER)?, gutter(p, "columnGutter", DEFAULT_COLUMN_GUTTER)?);
    let copy = copies_layers(p)?;
    let parts = split_outline(&panel_path(s, id)?, from, to, rows, columns)?;
    cut_into(s, id, "Split Panel", parts.into(), copy)
}

fn divide(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target(s, p)?;
    let count = |key: &str| match p.get(key) {
        None | Some(Value::Null) => Ok(1),
        Some(v) => v.as_u64().filter(|n| (1..=MAX_DIVISIONS).contains(n)).ok_or_else(|| bad(format!("`{key}` must be 1 to {MAX_DIVISIONS}"))),
    };
    let (rows, columns) = (count("rows")?, count("columns")?);
    if rows * columns < 2 {
        return Err(bad("divide into at least two rows or columns"));
    }
    let (row_gutter, column_gutter) = (gutter(p, "rowGutter", DEFAULT_ROW_GUTTER)?, gutter(p, "columnGutter", DEFAULT_COLUMN_GUTTER)?);
    let copy = copies_layers(p)?;
    let parts = divide_outline(&panel_path(s, id)?, rows, columns, row_gutter, column_gutter)?;
    cut_into(s, id, "Divide Panel", parts, copy)
}

pub fn specs() -> Vec<CommandSpec> {
    let spec = |id, label, params, enabled, run| CommandSpec { id, label, params, menu: &[], shortcut: None, journal: true, enabled, run };
    vec![
        spec(
            "layer.panel.new",
            "New Panel",
            r#"{"x":i32?,"y":i32?,"width":u32?,"height":u32?,"path":object?,"stroke":object|null?,"name":str?} (give either x, y, width and height or path, one closed outline; the border is 4 px black, inside, unless stroke says otherwise)"#,
            crate::edit_cmds::layer_new_mode_enabled,
            new_panel,
        ),
        spec(
            "layer.panel.split",
            "Split Panel",
            r#"{"layer":id?,"from":[x,y],"to":[x,y],"rowGutter":0..10000=30 (px, for a cut nearer the horizontal),"columnGutter":0..10000=15 (px, for one nearer the vertical),"content":"copy|empty"="copy"}"#,
            has_doc,
            split,
        ),
        spec(
            "layer.panel.divide",
            "Divide Panel",
            r#"{"layer":id?,"rows":1..20=1,"columns":1..20=1,"rowGutter":0..10000=30 (px),"columnGutter":0..10000=15 (px),"content":"copy|empty"="copy"}"#,
            has_doc,
            divide,
        ),
        spec(
            "layer.panel.set",
            "Panel Properties",
            r#"{"layer":id?,"path":object?,"stroke":object|null?,"name":str?}: the layers inside the panel keep their place"#,
            has_doc,
            set,
        ),
        CommandSpec { journal: false, ..spec("layer.panel.info", "Panel Info", r#"{"layer":id?}"#, has_doc, info) },
    ]
}

#[cfg(test)]
mod tests;
