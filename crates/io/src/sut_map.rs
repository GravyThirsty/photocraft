//! Clip Studio Paint brushes (`.sut`) → brush presets.
//!
//! The format was worked out from public samples; `clean-room/sut/` holds the record and
//! `docs/sut-format.md` the summary. A setting without an equivalent, or whose meaning the samples
//! could not settle, is listed in [`SutImport::warnings`] instead of being guessed or dropped
//! silently.

mod db;
#[cfg(any(test, feature = "testgen"))]
pub mod testkit;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};

use photocraft_paint::{
    BrushPreset, BrushSettings, Control, DualBrush, Dynamic, GrayTile, MAX_BRUSH_SIZE, MAX_SCATTER, MaskMode, Pattern, PresetCaptures, ResponseCurve,
    Scattering, ShapeDynamics, Texture, TipShape, Transfer,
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
    TipFlipX = "BrushPatternReverseHorizontal",
    TipFlipY = "BrushPatternReverseVertical",
    TextureImage = "TextureImage",
    TextureScale = "TextureScale2",
    TextureDensity = "TextureDensity",
    TextureInvert = "TextureReverseDensity",
    TextureEachTip = "TextureForPlot",
    TextureMode = "TextureCompositeMode",
    TextureBrightness = "TextureBrightness",
    TextureContrast = "TextureContrast",
    TextureRotation = "TextureRotate",
    SizeEffector = "BrushSizeEffector",
    OpacityEffector = "BrushOpacityEffector",
    FlowEffector = "BrushFlowEffector",
    ThicknessEffector = "BrushThicknessEffector",
    IntervalEffector = "BrushIntervalEffector",
    TextureDensityEffector = "TextureDensityEffector",
    RotationSources = "BrushRotationEffector",
    RotationRandom = "BrushRotationRandomScale",
    Spray = "BrushUseSpray",
    SpraySize = "BrushSpraySize",
    SprayDensity = "BrushSprayDensity",
    SprayFollowsSize = "BrushSpraySizeSyncBrushSize",
    SprayBias = "BrushSprayBias",
    SpraySizeEffector = "BrushSpraySizeEffector",
    SprayDensityEffector = "BrushSprayDensityEffector",
    SprayRotationSources = "BrushRotationEffectorInSpray",
    SprayRotationRandom = "BrushRotationRandomInSpray",
    Second = "UseDualBrush",
    SecondMode = "DualBrushCompositeMode",
    SecondSize = "DualSize",
    SecondHardness = "DualHardness",
    SecondInterval = "DualInterval",
    SecondIntervalType = "DualAutoIntervalType",
    SecondThickness = "DualThickness",
    SecondThicknessVertical = "DualVerticalThicknes",
    SecondRotation = "DualRotation",
    SecondUseTip = "DualUsePatternImage",
    SecondTip = "DualPatternImageArray",
    SecondSpray = "DualUseSpray",
    SecondSpraySize = "DualSpraySize",
    SecondSprayDensity = "DualSprayDensity",
    ColorEachTip = "BrushChangePatternColor",
    ColorEachStroke = "BrushChangeStrokeColor",
    Darken = "BrushBlendPatternByDarken",
    WaterColor = "BrushUseWaterColor",
    WaterEdge = "BrushUseWaterEdge",
    StartTaper = "BrushUseIn",
    EndTaper = "BrushUseOut",
    Ribbon = "BrushRibbon",
    Stabilize = "BrushUseRevision",
}

/// Settings that are only reported, when they are on.
const UNSUPPORTED: [(Key, &str); 9] = [
    (Key::ColorEachTip, "colour changes are not imported"),
    (Key::ColorEachStroke, "colour changes are not imported"),
    (Key::Darken, "marks that overlap by the darker one now build up"),
    (Key::WaterColor, "colour mixing is not imported"),
    (Key::WaterEdge, "the watercolour edge is not imported"),
    (Key::StartTaper, "the starting taper is not imported"),
    (Key::EndTaper, "the ending taper is not imported"),
    (Key::Ribbon, "a ribbon became separate marks that turn with the line"),
    (Key::Stabilize, "stroke stabilising is not imported"),
];

const PRESSURE: i32 = 16;
const TILT: i32 = 32;
const SPEED: i32 = 64;
const RANDOM: i32 = 128;

/// What turns the tip. The two lowest bits are always set and mean nothing here.
const TURN_UNUSED: i64 = 3;
const TURN_LEAN: i64 = 16;
const TURN_TWIST: i64 = 32;
const TURN_LINE: i64 = 64;
const TURN_RANDOM: i64 = 128;
/// The place of "random" in the list of ways to flip a tip.
const FLIP_RANDOM: i64 = 2;

/// What drives a setting, from its packed `…Effector` value.
#[derive(Debug, Default, PartialEq)]
struct Effector {
    sources: i32,
    /// Percentages for pressure, tilt, speed and random.
    lowest: [i32; 4],
    /// Tilt can raise a setting above its own value: the percentage for a pen lying flat.
    highest_tilt: i32,
    /// For pressure and for tilt.
    curves: [Vec<[f32; 2]>; 2],
}

impl Effector {
    fn parse(b: &[u8]) -> Option<Self> {
        let word = |i: usize| b.get(i * 4..i * 4 + 4)?.try_into().ok().map(i32::from_be_bytes);
        let mut at = usize::try_from(word(0)?).ok().filter(|h| *h >= 44)?;
        let mut out = Effector { sources: word(2)?, lowest: [word(3)?, word(4)?, word(5)?, word(6)?], highest_tilt: word(10)?, curves: Default::default() };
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
    /// The images with colours, or with light parts that would not be clear.
    coloured: HashSet<String>,
    pixels_left: u64,
}

impl Images {
    fn read(db: &Db) -> Result<Self, String> {
        let archives =
            db.rows("MaterialFile", &["OriginalPath", "FileData"])?.into_iter().filter_map(|r| Some((r.text(0)?.to_string(), r.blob(1)?.to_vec()))).collect();
        Ok(Images { archives, decoded: HashMap::new(), coloured: HashSet::new(), pixels_left: MAX_IMAGE_PIXELS })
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
        let pixels = image.to_rgba8();
        let vivid = |&[r, g, b, a]: &[u8; 4]| {
            let (light, dark) = (r.max(g).max(b), r.min(g).min(b));
            a > 128 && (light - dark > 32 || dark > 192)
        };
        if pixels.as_chunks::<4>().0.iter().any(vivid) {
            self.coloured.insert(path.to_string());
        }
        let paint: Vec<f32> = pixels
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
        // Over 100 % the tip is longer than it is wide (or the other way round), at `size` × this.
        let thickness = num(Key::Thickness).map_or(1.0, |v| (v / 100.0).clamp(0.01, 10.0));
        let stretched = thickness > 1.0;
        let ribbon = int(Key::Ribbon) != 0;
        let spray = int(Key::Spray) != 0;
        let area = num(Key::Size).map_or(d.size, |v| v.max(1.0));
        // Spraying scatters tips of their own size over the brush's.
        let tip = if spray { num(Key::SpraySize).map_or(area, |v| v.max(1.0)) } else { area };
        // The gap is a part of the brush's size. An automatic one leaves an old number behind, and is
        // close enough to draw a smooth line.
        let mut b = BrushSettings {
            size: (tip * thickness.max(1.0)).min(MAX_BRUSH_SIZE),
            hardness: percent(Key::Hardness, d.hardness),
            spacing: num(Key::Interval)
                .filter(|_| int(Key::IntervalType) == 0)
                .map_or(d.spacing, |v| spacing(v / 100.0 * usual(effector(row, Key::IntervalEffector)) * area, tip * thickness.min(1.0))),
            opacity: percent(Key::Opacity, d.opacity),
            flow: percent(Key::Flow, d.flow),
            roundness: if stretched { 1.0 / thickness } else { thickness },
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

        if int(Key::Second) != 0 {
            self.second(row, &mut b.dual_brush, warn);
        }

        let mut roundness = self.dynamic(row, Key::ThicknessEffector, warn);
        if stretched {
            warn("a tip stretched past its own shape may have a different size");
            if roundness.is_active() {
                warn("the thickness of a stretched tip no longer varies");
                roundness = Dynamic::default();
            }
        }
        // Roundness narrows a tip from top to bottom. The file can also narrow it across, and
        // stretching it one way is narrowing it the other: turn the tip a quarter clockwise, narrow
        // that, and turn it back.
        let across = (int(Key::ThicknessVertical) == 0) != stretched;
        let turned = across && (b.roundness < 1.0 || roundness.is_active());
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
                            if ribbon {
                                // The tips lie end to end, whatever the gap says: the image's height
                                // runs along the line, or its width after a quarter turn.
                                let upright = num(Key::Rotation).unwrap_or(0.0).to_radians().cos().abs() > std::f32::consts::FRAC_1_SQRT_2;
                                let along = if upright != turned { tile.height } else { tile.width };
                                b.spacing = spacing(along as f32, tile.width.max(tile.height) as f32 * thickness.min(1.0));
                            }
                            b.tip = TipShape::Sampled(tile).into();
                            if self.images.coloured.contains(&path) {
                                warn("a tip with colours or light parts of its own paints in one colour, by its darkness");
                            }
                            warn("the tip uses the file's reduced-size image, so a large brush looks softer");
                        }
                        None => warn("a tip image could not be read; the brush has a round tip"),
                    }
                }
                None => warn("a tip image could not be read; the brush has a round tip"),
            }
        }

        let mut shape = ShapeDynamics { size: self.dynamic(row, Key::SizeEffector, warn), roundness, ..Default::default() };
        if spray {
            let spread = std::mem::replace(&mut shape.size, self.dynamic(row, Key::SpraySizeEffector, warn));
            if int(Key::SprayFollowsSize) != 0 && shape.size.control == Control::Off {
                // The tips shrink with the area they are sprayed over. Their lowest size is shared.
                shape.size = Dynamic { jitter: shape.size.jitter, minimum: spread.minimum, ..spread };
            }
            b.scattering = self.spray(row, area / b.size, spread, &shape.size, warn);
        }
        let (sources, random) = if spray { (Key::SprayRotationSources, Key::SprayRotationRandom) } else { (Key::RotationSources, Key::RotationRandom) };
        shape.angle = turning(int(sources), percent(random, 0.0), warn);
        if ribbon {
            // The tip's height runs along the line, where Direction puts its width.
            b.angle = (b.angle - 90.0).rem_euclid(360.0);
            shape.angle.control = Control::Direction;
        }
        if int(Key::UseTip) != 0 {
            let flips = [int(Key::TipFlipX), int(Key::TipFlipY)];
            if flips.iter().any(|f| *f != 0 && *f != FLIP_RANDOM) {
                warn("a flipped tip is not imported");
            }
            let [x, y] = flips.map(|f| f == FLIP_RANDOM);
            (shape.flip_x_jitter, shape.flip_y_jitter) = if turned { (y, x) } else { (x, y) };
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

    /// Tips scattered up to `spread` tip lengths apart, some at each step.
    fn spray(&self, row: &Row, spread: f32, mut scatter: Dynamic, size: &Dynamic, warn: &mut dyn FnMut(&'static str)) -> Scattering {
        warn("sprayed marks spread evenly over the brush");
        if row.num(Key::SprayBias as usize).is_some_and(|v| v != 0.0) {
            warn("spray that gathers in the middle or at the edge spreads evenly");
        }
        // The spread is measured in tips, so tips that follow the pen already take it along.
        if size.control != Control::Off || scatter.control == Control::PenTilt {
            scatter = Dynamic::default();
        }
        scatter.jitter = spread.clamp(0.0, MAX_SCATTER);
        Scattering {
            enabled: true,
            scatter,
            both_axes: true,
            count: row.int(Key::SprayDensity as usize).unwrap_or(1).clamp(1, 16) as u32,
            count_jitter: self.dynamic(row, Key::SprayDensityEffector, warn),
        }
    }

    /// The second shape, where it cuts into the first.
    fn second(&mut self, row: &Row, out: &mut DualBrush, warn: &mut dyn FnMut(&'static str)) {
        let num = |k: Key| row.num(k as usize).map(|v| v as f32);
        let int = |k: Key| row.int(k as usize).unwrap_or(0);
        let Some((mode, near)) = mask_mode(int(Key::SecondMode)) else {
            warn("the second brush shape is not imported");
            return;
        };
        if near {
            warn("the second shape's mode became the nearest one PhotoCraft has");
        }
        warn("the second brush shape no longer follows the pen, and its texture is not imported");
        let thickness = num(Key::SecondThickness).map_or(1.0, |v| (v / 100.0).clamp(0.01, 1.0));
        let area = num(Key::SecondSize).map_or(out.size, |v| v.max(1.0));
        let spray = int(Key::SecondSpray) != 0;
        let size = if spray { num(Key::SecondSpraySize).map_or(area, |v| v.max(1.0)) } else { area };
        let turned = int(Key::SecondThicknessVertical) == 0 && thickness < 1.0;
        *out = DualBrush {
            enabled: true,
            mode,
            size: size.min(MAX_BRUSH_SIZE),
            hardness: num(Key::SecondHardness).map_or(1.0, |v| (v / 100.0).clamp(0.0, 1.0)),
            roundness: thickness,
            angle: (num(Key::SecondRotation).unwrap_or(0.0) + if turned { 90.0 } else { 0.0 }).rem_euclid(360.0),
            spacing: num(Key::SecondInterval)
                .filter(|_| int(Key::SecondIntervalType) == 0)
                .map_or(BrushSettings::default().spacing, |v| spacing(v / 100.0 * area, size)),
            scatter: if spray { (area / size).clamp(0.0, MAX_SCATTER) } else { 0.0 },
            both_axes: spray,
            count: if spray { int(Key::SecondSprayDensity).clamp(1, 16) as u32 } else { 1 },
            ..DualBrush::default()
        };
        if int(Key::SecondUseTip) != 0 {
            match row.blob(Key::SecondTip as usize).and_then(first_reference).and_then(|(_, path)| self.images.get(&path, turned)) {
                Some(tile) => out.tip = TipShape::Sampled(tile),
                None => warn("a tip image could not be read; the brush has a round tip"),
            }
        }
    }

    fn texture(&self, row: &Row, tile: GrayTile, warn: &mut dyn FnMut(&'static str)) -> Texture {
        let num = |k: Key| row.num(k as usize).map(|v| v as f32);
        let int = |k: Key| row.int(k as usize).unwrap_or(0);
        let (w, h, v) = fit(tile.width, tile.height, tile.to_f32(), MAX_PATTERN_EDGE);
        let (mode, near) = mask_mode(int(Key::TextureMode)).unwrap_or((MaskMode::Multiply, true));
        if near {
            warn("the texture's mode became the nearest one PhotoCraft has");
        }
        if [Key::TextureBrightness, Key::TextureContrast, Key::TextureRotation].into_iter().any(|k| num(k).is_some_and(|v| v != 0.0)) {
            warn("the texture's brightness, contrast and rotation are not imported");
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

/// What a setting is multiplied by with the pen pressed halfway and chance in the middle.
fn usual(effector: Option<Effector>) -> f32 {
    let Some(e) = effector else { return 1.0 };
    let [low_pressure, _, _, low_random] = e.lowest.map(|v| (v as f32 / 100.0).clamp(0.0, 1.0));
    let mut out = 1.0;
    if e.sources & PRESSURE != 0 {
        let curve = &e.curves[0];
        let y = curve.windows(2).find(|w| w[0][0] <= 0.5 && w[1][0] >= 0.5).map_or(1.0, |w| {
            let across = (w[1][0] - w[0][0]).max(1e-6);
            w[0][1] + (w[1][1] - w[0][1]) * (0.5 - w[0][0]) / across
        });
        out *= low_pressure + (1.0 - low_pressure) * y.clamp(0.0, 1.0);
    }
    if e.sources & RANDOM != 0 {
        out *= (1.0 + low_random) / 2.0;
    }
    out
}

/// PhotoCraft measures the distance between marks in widths of the tip's narrow side.
fn spacing(distance: f32, narrow: f32) -> f32 {
    (distance / narrow.max(0.01)).clamp(0.01, 10.0)
}

/// How a texture or a second shape cuts into the tip, by the file's number; `true` is only the
/// nearest mode. `None` for a number that does not cut.
fn mask_mode(number: i64) -> Option<(MaskMode, bool)> {
    Some(match number {
        1 => (MaskMode::Multiply, false),
        2 => (MaskMode::Subtract, false),
        3 => (MaskMode::Darken, true),
        4 => (MaskMode::LinearHeight, true),
        5 => (MaskMode::Overlay, false),
        6 => (MaskMode::ColorDodge, false),
        7 => (MaskMode::HardMix, false),
        8 => (MaskMode::Height, false),
        _ => return None,
    })
}

/// What turns the tip, from the sources and how far chance turns it.
fn turning(sources: i64, random: f32, warn: &mut dyn FnMut(&'static str)) -> Dynamic {
    let mut d = Dynamic::default();
    if sources & TURN_RANDOM != 0 {
        d.jitter = random;
    }
    let mut controls = [(TURN_LINE, Control::Direction), (TURN_TWIST, Control::Rotation), (TURN_LEAN, Control::PenTilt)]
        .into_iter()
        .filter(|(bit, _)| sources & bit != 0)
        .map(|(_, control)| control);
    if let Some(control) = controls.next() {
        d.control = control;
        warn("the tip turns with the pen or the line, but may start from another angle");
    }
    if controls.next().is_some() || sources & !(TURN_UNUSED | TURN_LEAN | TURN_TWIST | TURN_LINE | TURN_RANDOM) != 0 {
        warn("something else that turned the tip is not imported");
    }
    d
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
        // A response never falls, so a small dip is levelled out; one that ends lower than it starts
        // would become flat and is left out.
        let rises = curve.is_sorted_by(|a, b| a[1] <= b[1]);
        let falls = !rises && curve.first().zip(curve.last()).is_none_or(|(a, b)| a[1] >= b[1]);
        // Tilt runs from a pen lying flat to an upright one, which paints the set value.
        let grows = control == Control::PenTilt && (e.highest_tilt > 100 || falls);
        if grows {
            warn("a setting that grows as the pen tilts no longer follows the pen");
        } else if falls {
            warn("a setting that falls as the pen presses harder no longer follows the pen");
        } else {
            if !rises {
                warn("a dip in a pen curve was levelled out");
            }
            d = Dynamic { control, minimum, curve: if curve.is_empty() { ResponseCurve::LINEAR } else { ResponseCurve::new(curve) }, ..d };
        }
    }
    if e.sources & RANDOM != 0 {
        d.jitter = 1.0 - low_random;
    }
    d
}
