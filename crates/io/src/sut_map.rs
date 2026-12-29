//! Clip Studio Paint brushes (`.sut`) → brush presets.
//!
//! The format was worked out from one public sample; `clean-room/sut/` holds the record and
//! `docs/sut-format.md` the summary. A setting without an equivalent, or whose meaning the sample
//! could not settle, is listed in [`SutImport::warnings`] instead of being guessed or dropped
//! silently.

mod db;
#[cfg(any(test, feature = "testgen"))]
pub mod testkit;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};

use photocraft_paint::{
    BrushPreset, BrushSettings, Control, Dynamic, GrayTile, MAX_BRUSH_SIZE, MaskMode, Pattern, PresetCaptures, ResponseCurve, ShapeDynamics, Texture, TipShape,
    Transfer,
};

use crate::abr_map::{MAX_PATTERN_EDGE, MAX_TIP_EDGE, bound_group_name, fit};
pub use db::Value;
use db::{Db, Row};

/// Deepest folder kept.
const MAX_DEPTH: usize = 16;
/// Pixels decoded from one file's images; brushes past it keep a round tip.
const MAX_IMAGE_PIXELS: u64 = 64 << 20;
/// The image archives hold five members.
const MAX_MEMBERS: usize = 64;

/// The presets read from one file plus everything that could not be mapped.
#[derive(Clone, Debug, Default)]
pub struct SutImport {
    pub presets: Vec<BrushPreset>,
    pub warnings: Vec<String>,
}

/// Declares the settings read and an enum that names their places in a [`Row`].
macro_rules! settings {
    ($($name:ident = $column:literal),* $(,)?) => {
        #[derive(Clone, Copy)]
        enum Key { $($name),* }
        const COLUMNS: &[&str] = &[$($column),*];
    };
}

settings! {
    Id = "VariantID",
    Size = "BrushSize",
    SizeUnit = "BrushSizeUnit",
    Opacity = "Opacity",
    Flow = "BrushFlow",
    Hardness = "BrushHardness",
    Interval = "BrushInterval",
    IntervalType = "BrushAutoIntervalType",
    Thickness = "BrushThickness",
    // The column's own spelling.
    ThicknessVertical = "BrushVerticalThicknes",
    Rotation = "BrushRotation",
    AntiAlias = "AntiAlias",
    CompositeMode = "CompositeMode",
    UseTip = "BrushUsePatternImage",
    Tip = "BrushPatternImageArray",
    TextureImage = "TextureImage",
    TextureScale = "TextureScale2",
    TextureDensity = "TextureDensity",
    TextureInvert = "TextureReverseDensity",
    TextureEachTip = "TextureForPlot",
    TextureMode = "TextureCompositeMode",
    SizeEffector = "BrushSizeEffector",
    OpacityEffector = "BrushOpacityEffector",
    FlowEffector = "BrushFlowEffector",
    ThicknessEffector = "BrushThicknessEffector",
    IntervalEffector = "BrushIntervalEffector",
    TextureDensityEffector = "TextureDensityEffector",
    RotationSources = "BrushRotationEffector",
    RotationRandom = "BrushRotationRandomScale",
    Spray = "BrushUseSpray",
    WaterColor = "BrushUseWaterColor",
    WaterEdge = "BrushUseWaterEdge",
    StartTaper = "BrushUseIn",
    EndTaper = "BrushUseOut",
    Ribbon = "BrushRibbon",
    Stabilize = "BrushUseRevision",
}

/// Settings that are only reported, when they are on.
const UNSUPPORTED: [(Key, &str); 7] = [
    (Key::Spray, "the spraying effect is not imported"),
    (Key::WaterColor, "colour mixing is not imported"),
    (Key::WaterEdge, "the watercolour edge is not imported"),
    (Key::StartTaper, "the starting taper is not imported"),
    (Key::EndTaper, "the ending taper is not imported"),
    (Key::Ribbon, "the ribbon is not imported"),
    (Key::Stabilize, "stroke stabilising is not imported"),
];

const PRESSURE: i32 = 16;
const TILT: i32 = 32;
const SPEED: i32 = 64;
const RANDOM: i32 = 128;

/// What drives a setting, from its packed `…Effector` value.
#[derive(Debug, Default, PartialEq)]
struct Effector {
    sources: i32,
    /// Percentages for pressure, tilt, speed and random.
    lowest: [i32; 4],
    /// For pressure and for tilt.
    curves: [Vec<[f32; 2]>; 2],
}

impl Effector {
    fn parse(b: &[u8]) -> Option<Self> {
        let word = |i: usize| b.get(i * 4..i * 4 + 4)?.try_into().ok().map(i32::from_be_bytes);
        let mut at = usize::try_from(word(0)?).ok().filter(|h| *h >= 44)?;
        let mut out = Effector { sources: word(2)?, lowest: [word(3)?, word(4)?, word(5)?, word(6)?], curves: Default::default() };
        for (curve, size) in out.curves.iter_mut().zip([word(8)?, word(9)?]) {
            let end = at.checked_add(usize::try_from(size).ok()?)?;
            let data = b.get(at..end)?;
            at = end;
            if data.is_empty() {
                continue;
            }
            let word = |i: usize| data.get(i * 4..i * 4 + 4)?.try_into().ok().map(u32::from_be_bytes);
            if (word(0)?, word(2)?) != (12, 16) {
                return None;
            }
            let points = data.get(12..)?.as_chunks::<16>().0;
            if points.len() != word(1)? as usize {
                return None;
            }
            // More points than a curve holds are an error in the file, not a finer curve.
            *curve = points
                .iter()
                .take(ResponseCurve::MAX_POINTS)
                .map(|p| {
                    let (x, y) = p.split_at(8);
                    let f = |b: &[u8]| b.try_into().map_or(f32::NAN, |b| f64::from_be_bytes(b) as f32);
                    [f(x), f(y)]
                })
                .collect();
        }
        Some(out)
    }
}

/// The number of images in a reference list and the path of the first.
fn first_reference(b: &[u8]) -> Option<(u32, String)> {
    let word = |at: usize| b.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_be_bytes);
    let entries = word(0)? as usize;
    let count = word(4)?;
    if count == 0 {
        return None;
    }
    let text = entries.checked_add(8)?;
    let length = word(entries.checked_add(4)?)? as usize;
    let units: Vec<u16> = b.get(text..text.checked_add(length)?)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    Some((count, String::from_utf16_lossy(&units)))
}

/// Read a `.sut` file into presets in group `group` (usually the file name). The file's own folders
/// become each preset's [`BrushPreset::folder`]. `ctl` is checked before each brush: a cancelled
/// import fails with "cancelled".
pub fn read_sut_with(bytes: &[u8], group: &str, ctl: &photocraft_raster::Interrupt) -> Result<SutImport, String> {
    let fail = |e: String| format!("not a readable brush file (.sut): {e}");
    let db = Db::open(bytes).map_err(fail)?;
    if !db.has("Node") || !db.has("Variant") {
        return Err(fail("it holds no brushes".into()));
    }
    let nodes = Nodes::read(&db).map_err(fail)?;
    let variants = db.rows("Variant", COLUMNS).map_err(fail)?;
    let by_id: HashMap<i64, &Row> = variants.iter().filter_map(|r| Some((r.int(Key::Id as usize)?, r))).collect();
    ctl.progress(0.1);
    let mut m = Mapper { images: Images::read(&db).map_err(fail)?, warnings: BTreeMap::new() };
    let group = bound_group_name(group);
    let mut out = SutImport::default();
    let total = nodes.list.len().max(1) as f32;
    for (i, node) in nodes.list.iter().enumerate() {
        ctl.check().map_err(|e| e.to_string())?;
        ctl.progress(0.1 + 0.9 * i as f32 / total);
        let Some(row) = node.variant.and_then(|v| by_id.get(&v)) else { continue };
        let mut brush = m.brush(row);
        let name =
            Some(bound_group_name(node.name.trim())).filter(|n| !n.is_empty()).map_or_else(|| format!("Brush {}", out.presets.len() + 1), str::to_string);
        if !matches!(*brush.tip, TipShape::Round) {
            brush.tip_name = Some(name.clone());
        }
        out.presets.push(BrushPreset { name, brush, builtin: false, group: group.to_string(), folder: nodes.folder(i), captures: PresetCaptures::default() });
    }
    if out.presets.is_empty() {
        return Err(fail("it holds no brushes".into()));
    }
    out.warnings = m
        .warnings
        .into_iter()
        .map(|(w, n)| if out.presets.len() > 1 { format!("{w} ({n} of {} brushes)", out.presets.len()) } else { w.to_string() })
        .collect();
    Ok(out)
}

struct Node {
    name: String,
    variant: Option<i64>,
    parent: Option<usize>,
}

struct Nodes {
    list: Vec<Node>,
}

impl Nodes {
    fn read(db: &Db) -> Result<Self, String> {
        let rows = db.rows("Node", &["NodeUuid", "NodeName", "NodeVariantID", "NodeNextUuid", "NodeFirstChildUuid"])?;
        let id = |r: &Row, i: usize| <[u8; 16]>::try_from(r.blob(i)?).ok();
        let by_id: HashMap<[u8; 16], usize> = rows.iter().enumerate().filter_map(|(i, r)| Some((id(r, 0)?, i))).collect();
        let link = |i: usize, column: usize| rows.get(i).and_then(|r| id(r, column)).and_then(|u| by_id.get(&u)).copied();
        let mut list: Vec<Node> = rows.iter().map(|r| Node { name: r.text(1).unwrap_or_default().to_string(), variant: r.int(2), parent: None }).collect();
        for parent in 0..list.len() {
            let mut child = link(parent, 4);
            // Each node gets one parent, so a chain of siblings that loops still ends.
            while let Some(c) = child {
                let Some(node) = list.get_mut(c).filter(|n| n.parent.is_none()) else { break };
                node.parent = Some(parent);
                child = link(c, 3);
            }
        }
        Ok(Nodes { list })
    }

    /// The names of the folders a node is in, outermost first.
    fn folder(&self, node: usize) -> Vec<String> {
        let up = |i: &usize| self.list.get(*i).and_then(|n| n.parent);
        let mut out: Vec<String> = std::iter::successors(up(&node), up)
            .take(MAX_DEPTH)
            .filter_map(|i| self.list.get(i))
            .map(|n| bound_group_name(n.name.trim()).to_string())
            .filter(|n| !n.is_empty())
            .collect();
        out.reverse();
        out
    }
}

/// The file's images by path, decoded when a brush first uses them.
struct Images {
    archives: HashMap<String, Vec<u8>>,
    /// By path and quarter turn. Brushes that share an image share its samples.
    decoded: HashMap<(String, bool), Option<GrayTile>>,
    pixels_left: u64,
}

impl Images {
    fn read(db: &Db) -> Result<Self, String> {
        let archives =
            db.rows("MaterialFile", &["OriginalPath", "FileData"])?.into_iter().filter_map(|r| Some((r.text(0)?.to_string(), r.blob(1)?.to_vec()))).collect();
        Ok(Images { archives, decoded: HashMap::new(), pixels_left: MAX_IMAGE_PIXELS })
    }

    /// The image's paint amount (darkness × opacity); `turned` gives it a quarter turn clockwise.
    fn get(&mut self, path: &str, turned: bool) -> Option<GrayTile> {
        let key = (path.to_string(), turned);
        if let Some(t) = self.decoded.get(&key) {
            return t.clone();
        }
        let tile = if turned { self.get(path, false).map(|t| turn_clockwise(&t)) } else { self.decode(path) };
        self.decoded.insert(key, tile.clone());
        tile
    }

    fn decode(&mut self, path: &str) -> Option<GrayTile> {
        let archive = self.archives.get(path)?;
        let listing = craft::tar::tar(archive, MAX_MEMBERS)?;
        let member = listing.members.iter().find(|m| m.name == "thumbnail/thumbnail.png")?;
        let png = craft::tar::member_data(archive, member)?;
        let options = photocraft_codecs::DecodeOptions {
            limits: photocraft_codecs::Limits { max_width: MAX_TIP_EDGE, max_height: MAX_TIP_EDGE, max_pixels: self.pixels_left, max_alloc: 64 << 20 },
            ..Default::default()
        };
        let image = photocraft_codecs::decode_as_with(photocraft_codecs::Format::Png, png, &options).ok()?;
        let (w, h) = (image.width(), image.height());
        self.pixels_left = self.pixels_left.saturating_sub(u64::from(w) * u64::from(h));
        let paint: Vec<f32> = image
            .to_rgba8()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[r, g, b, a]| {
                let light = (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) / 255.0;
                (1.0 - light).clamp(0.0, 1.0) * f32::from(a) / 255.0
            })
            .collect();
        // An empty image would paint nothing.
        if paint.len() != w as usize * h as usize || !paint.iter().any(|v| *v > 1e-4) {
            return None;
        }
        Some(GrayTile::from_f32(w, h, &paint))
    }
}

fn turn_clockwise(t: &GrayTile) -> GrayTile {
    let (w, h) = (t.height, t.width);
    GrayTile::from_fn(w, h, |x, y| t.get(y, w - 1 - x))
}

struct Mapper {
    images: Images,
    /// Each warning with the number of brushes it is about.
    warnings: BTreeMap<&'static str, usize>,
}

impl Mapper {
    fn brush(&mut self, row: &Row) -> BrushSettings {
        let mut notes = std::collections::BTreeSet::new();
        let brush = self.map(row, &mut |w| {
            notes.insert(w);
        });
        for n in notes {
            *self.warnings.entry(n).or_default() += 1;
        }
        brush
    }

    fn map(&mut self, row: &Row, warn: &mut dyn FnMut(&'static str)) -> BrushSettings {
        let num = |k: Key| row.num(k as usize).map(|v| v as f32);
        let int = |k: Key| row.int(k as usize).unwrap_or(0);
        let percent = |k: Key, default: f32| num(k).map_or(default, |v| (v / 100.0).clamp(0.0, 1.0));
        let d = BrushSettings::default();
        let mut b = BrushSettings {
            size: num(Key::Size).map_or(d.size, |v| v.clamp(1.0, MAX_BRUSH_SIZE)),
            hardness: percent(Key::Hardness, d.hardness),
            spacing: num(Key::Interval).map_or(d.spacing, |v| v.clamp(0.01, 10.0)),
            opacity: percent(Key::Opacity, d.opacity),
            flow: percent(Key::Flow, d.flow),
            roundness: percent(Key::Thickness, 1.0).max(0.01),
            angle: num(Key::Rotation).unwrap_or(0.0).rem_euclid(360.0),
            // A file without the setting keeps smooth edges.
            aliased: row.int(Key::AntiAlias as usize) == Some(0),
            ..d
        };
        if int(Key::SizeUnit) != 0 {
            warn("the size is not in pixels, so it may be wrong");
        }
        if int(Key::IntervalType) != 0 {
            warn("an automatic gap became a fixed spacing");
        }
        if int(Key::CompositeMode) != 0 {
            warn("the blending mode is not imported; the brush paints in Normal");
        }
        for (key, text) in UNSUPPORTED {
            if int(key) != 0 {
                warn(text);
            }
        }

        let thickness = self.dynamic(row, Key::ThicknessEffector, warn);
        // Roundness narrows a tip from top to bottom. The file can also narrow it across: turn the
        // tip a quarter clockwise, narrow that, and turn it back.
        let turned = int(Key::ThicknessVertical) == 0 && (b.roundness < 1.0 || thickness.is_active());
        if turned {
            b.angle = (b.angle + 90.0).rem_euclid(360.0);
        }
        if int(Key::UseTip) != 0 {
            match row.blob(Key::Tip as usize).and_then(first_reference) {
                Some((count, path)) => {
                    if count > 1 {
                        warn("only the first of several tip images is used");
                    }
                    match self.images.get(&path, turned) {
                        Some(tile) => {
                            b.tip = TipShape::Sampled(tile).into();
                            warn("the tip uses the file's reduced-size image, so a large brush looks softer");
                        }
                        None => warn("a tip image could not be read; the brush has a round tip"),
                    }
                }
                None => warn("a tip image could not be read; the brush has a round tip"),
            }
        }

        let mut shape = ShapeDynamics { size: self.dynamic(row, Key::SizeEffector, warn), roundness: thickness, ..Default::default() };
        let sources = int(Key::RotationSources);
        if sources & i64::from(RANDOM) != 0 {
            shape.angle.jitter = percent(Key::RotationRandom, 0.0);
        }
        if sources & !i64::from(RANDOM) != 0 {
            warn("the tip's angle no longer follows the pen or the line");
        }
        shape.enabled = true;
        shape.enabled = shape.is_active();
        b.shape_dynamics = shape;
        let transfer =
            Transfer { opacity: self.dynamic(row, Key::OpacityEffector, warn), flow: self.dynamic(row, Key::FlowEffector, warn), ..Default::default() };
        b.transfer = Transfer { enabled: transfer.opacity.is_active() || transfer.flow.is_active(), ..transfer };
        if effector(row, Key::IntervalEffector).is_some_and(|e| e.sources != 0) {
            warn("the gap between marks no longer varies");
        }
        if let Some((_, path)) = row.blob(Key::TextureImage as usize).and_then(first_reference) {
            match self.images.get(&path, false) {
                Some(tile) => b.texture = self.texture(row, tile, warn),
                None => warn("a texture could not be read"),
            }
        }
        b
    }

    fn texture(&self, row: &Row, tile: GrayTile, warn: &mut dyn FnMut(&'static str)) -> Texture {
        let num = |k: Key| row.num(k as usize).map(|v| v as f32);
        let int = |k: Key| row.int(k as usize).unwrap_or(0);
        let (w, h, v) = fit(tile.width, tile.height, tile.to_f32(), MAX_PATTERN_EDGE);
        // The modes in the order of the file's numbers; `true` is only the nearest one.
        let (mode, near) = match int(Key::TextureMode) {
            1 => (MaskMode::Multiply, false),
            2 => (MaskMode::Subtract, false),
            3 => (MaskMode::Darken, true),
            4 => (MaskMode::LinearHeight, true),
            5 => (MaskMode::Overlay, false),
            6 => (MaskMode::ColorDodge, false),
            7 => (MaskMode::HardMix, false),
            8 => (MaskMode::Height, false),
            _ => (MaskMode::Multiply, true),
        };
        if near {
            warn("the texture's mode became the nearest one PhotoCraft has");
        }
        warn("the texture uses the file's reduced-size image, so its scale may differ");
        Texture {
            enabled: true,
            pattern: Pattern::Tile(GrayTile::from_f32(w, h, &v)),
            invert: int(Key::TextureInvert) != 0,
            scale: num(Key::TextureScale).map_or(1.0, |v| (v / 100.0).clamp(0.01, 10.0)),
            each_tip: int(Key::TextureEachTip) != 0,
            mode,
            depth: num(Key::TextureDensity).map_or(1.0, |v| (v / 100.0).clamp(0.0, 1.0)),
            depth_jitter: self.dynamic(row, Key::TextureDensityEffector, warn),
            ..Default::default()
        }
    }

    fn dynamic(&self, row: &Row, key: Key, warn: &mut dyn FnMut(&'static str)) -> Dynamic {
        if row.blob(key as usize).is_none() {
            return Dynamic::default();
        }
        let Some(e) = effector(row, key) else {
            warn("a pen setting could not be read");
            return Dynamic::default();
        };
        dynamic(&e, warn)
    }
}

fn effector(row: &Row, key: Key) -> Option<Effector> {
    Effector::parse(row.blob(key as usize)?)
}

/// One of the file's settings can follow the pen's pressure, its tilt, its speed and chance at the
/// same time; a [`Dynamic`] follows one control and chance.
fn dynamic(e: &Effector, warn: &mut dyn FnMut(&'static str)) -> Dynamic {
    let mut d = Dynamic::default();
    let [low_pressure, low_tilt, _, low_random] = e.lowest.map(|v| (v as f32 / 100.0).clamp(0.0, 1.0));
    let [pressure, tilt] = &e.curves;
    if e.sources & SPEED != 0 {
        warn("settings no longer follow the pen's speed");
    }
    if e.sources & (PRESSURE | TILT) == PRESSURE | TILT {
        warn("a setting that follows pressure and tilt now follows pressure only");
    }
    let control = if e.sources & PRESSURE != 0 {
        Some((Control::PenPressure, low_pressure, pressure))
    } else if e.sources & TILT != 0 {
        Some((Control::PenTilt, low_tilt, tilt))
    } else {
        None
    };
    if let Some((control, minimum, curve)) = control {
        // A response never falls: turned into a flat one, this would paint the wrong way round.
        if curve.is_sorted_by(|a, b| a[1] <= b[1]) {
            d = Dynamic { control, minimum, curve: if curve.is_empty() { ResponseCurve::LINEAR } else { ResponseCurve::new(curve) }, ..d };
        } else {
            warn("a setting that falls as the pen presses harder no longer follows the pen");
        }
    }
    if e.sources & RANDOM != 0 {
        d.jitter = 1.0 - low_random;
    }
    d
}
