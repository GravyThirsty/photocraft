use photocraft_raster::Interrupt;

use super::testkit::{Brush, archive, archive_of, database, effector, effector_up_to, references, sut};
use super::*;

const RISING: [[f64; 2]; 3] = [[0.0, 0.0], [0.5, 0.2], [1.0, 1.0]];

fn read(bytes: &[u8]) -> SutImport {
    read_sut_with(bytes, "Kit", &Interrupt::NONE).unwrap()
}

/// One brush called "Ink" with these settings.
fn one(settings: Vec<(&str, Value)>, images: &[(&str, Value)]) -> (BrushSettings, Vec<String>) {
    let mut r = read(&sut(&[Brush { name: "Ink", settings, ..Default::default() }], images));
    assert_eq!(r.presets.len(), 1);
    (r.presets.remove(0).brush, r.warnings)
}

fn mentions(warnings: &[String], what: &str) -> bool {
    warnings.iter().any(|w| w.contains(what))
}

#[test]
fn plain_settings_become_brush_settings() {
    let (b, warnings) = one(
        vec![
            ("BrushSize", Value::Real(42.5)),
            ("Opacity", Value::Int(80)),
            ("BrushFlow", Value::Int(30)),
            ("BrushHardness", Value::Int(60)),
            ("BrushInterval", Value::Real(15.0)),
            ("BrushRotation", Value::Real(-30.0)),
            ("AntiAlias", Value::Int(2)),
        ],
        &[],
    );
    assert_eq!((b.size, b.opacity, b.flow, b.hardness, b.spacing), (42.5, 0.8, 0.3, 0.6, 0.15));
    assert_eq!((b.angle, b.roundness, b.aliased), (330.0, 1.0, false));
    assert!(matches!(*b.tip, TipShape::Round));
    assert!(!b.shape_dynamics.enabled && !b.transfer.enabled && !b.texture.enabled);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn missing_settings_keep_the_defaults() {
    let (b, warnings) = one(vec![], &[]);
    assert_eq!(b, BrushSettings::default());
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn no_anti_aliasing_gives_hard_edges() {
    assert!(one(vec![("AntiAlias", Value::Int(0))], &[]).0.aliased);
}

#[test]
fn pen_pressure_keeps_its_lowest_value_and_curve() {
    let (b, _) =
        one(vec![("BrushSizeEffector", effector(16, [20, 0, 0, 0], [&RISING, &[]])), ("BrushFlowEffector", effector(32, [0, 40, 0, 0], [&[], &RISING]))], &[]);
    let curve = ResponseCurve::new(&[[0.0, 0.0], [0.5, 0.2], [1.0, 1.0]]);
    assert!(b.shape_dynamics.enabled && b.transfer.enabled);
    assert_eq!(b.shape_dynamics.size, Dynamic { control: Control::PenPressure, minimum: 0.2, curve, ..Default::default() });
    assert_eq!(b.transfer.flow, Dynamic { control: Control::PenTilt, minimum: 0.4, curve, ..Default::default() });
    assert!(!b.transfer.opacity.is_active());
}

#[test]
fn chance_becomes_jitter() {
    let (b, _) = one(
        vec![
            ("BrushOpacityEffector", effector(128, [0, 0, 0, 25], [&[], &[]])),
            ("BrushRotationEffector", Value::Int(128)),
            ("BrushRotationRandomScale", Value::Int(10)),
        ],
        &[],
    );
    assert_eq!(b.transfer.opacity, Dynamic::jitter(0.75));
    assert_eq!(b.shape_dynamics.angle, Dynamic::jitter(0.1));
}

#[test]
fn what_cannot_be_kept_is_reported() {
    let (b, warnings) = one(
        vec![
            ("BrushSizeEffector", effector(16 | 32 | 64, [0; 4], [&RISING, &RISING])),
            ("BrushOpacityEffector", effector(16, [0; 4], [&[[0.0, 1.0], [1.0, 0.2]], &[]])),
            ("BrushIntervalEffector", effector(64, [0; 4], [&[], &[]])),
            ("BrushFlowEffector", Value::Blob(vec![1, 2, 3])),
            ("BrushRotationEffector", Value::Int(3 | 256)),
            ("CompositeMode", Value::Int(2)),
            ("BrushUseSpray", Value::Int(1)),
            ("UseDualBrush", Value::Int(1)),
            ("BrushChangeStrokeColor", Value::Int(1)),
        ],
        &[],
    );
    assert_eq!(b.shape_dynamics.size.control, Control::PenPressure);
    assert!(!b.transfer.enabled);
    for what in [
        "speed",
        "pressure only",
        "presses harder",
        "gap",
        "could not be read",
        "turned the tip",
        "blending mode",
        "spraying",
        "second brush",
        "colour changes",
    ] {
        assert!(mentions(&warnings, what), "{what}: {warnings:?}");
    }
}

#[test]
fn a_gap_is_a_percentage_and_an_automatic_one_has_no_number() {
    let gap = |kind, v| one(vec![("BrushInterval", Value::Real(v)), ("BrushAutoIntervalType", Value::Int(kind))], &[]);
    assert_eq!((gap(0, 129.0).0.spacing, gap(0, 0.1).0.spacing), (1.29, 0.01));
    for kind in 1..=3 {
        let (b, warnings) = gap(kind, 79.4);
        assert_eq!(b.spacing, BrushSettings::default().spacing);
        assert!(mentions(&warnings, "automatic gap"));
    }
}

#[test]
fn a_pressure_curve_with_a_dip_still_follows_the_pen() {
    let (b, warnings) = one(vec![("BrushSizeEffector", effector(16, [30, 0, 0, 0], [&[[0.0, 0.2], [0.5, 0.1], [1.0, 0.8]], &[]]))], &[]);
    let size = b.shape_dynamics.size;
    assert_eq!((size.control, size.minimum), (Control::PenPressure, 0.3));
    assert_eq!(size.curve.points(), [[0.0, 0.2], [0.5, 0.2], [1.0, 0.8]]);
    assert!(mentions(&warnings, "dip") && !mentions(&warnings, "presses harder"), "{warnings:?}");
}

/// An upright pen, and a mouse, paint the size the brush is set to.
#[test]
fn growing_with_tilt_leaves_the_set_size() {
    let falling: [[f64; 2]; 2] = [[0.0, 1.0], [1.0, 0.0]];
    for packed in [effector_up_to(225, 32, [0, 100, 0, 0], [&[], &falling]), effector(32, [0, 40, 0, 0], [&[], &falling])] {
        let (b, warnings) = one(vec![("BrushSize", Value::Int(50)), ("BrushSizeEffector", packed)], &[]);
        assert_eq!((b.size, b.shape_dynamics.enabled), (50.0, false));
        assert!(mentions(&warnings, "pen tilts"), "{warnings:?}");
    }
}

#[test]
fn the_tip_turns_with_the_line_or_the_pen() {
    let turn = |sources| one(vec![("BrushRotationEffector", Value::Int(sources)), ("BrushRotationRandomScale", Value::Int(25))], &[]);
    let (still, warnings) = turn(3);
    assert!(!still.shape_dynamics.enabled && warnings.is_empty(), "{warnings:?}");
    for (source, control) in [(64, Control::Direction), (32, Control::Rotation), (16, Control::PenTilt)] {
        let (b, warnings) = turn(3 | source);
        assert_eq!((b.shape_dynamics.enabled, b.shape_dynamics.angle), (true, Dynamic::controlled(control)));
        assert!(mentions(&warnings, "another angle"));
    }
    assert_eq!(turn(3 | 64 | 128).0.shape_dynamics.angle, Dynamic { jitter: 0.25, ..Dynamic::controlled(Control::Direction) });
}

#[test]
fn a_ribbon_lays_its_tips_along_the_line() {
    let (b, warnings) = one(vec![("BrushRibbon", Value::Int(1)), ("BrushAutoIntervalType", Value::Int(2)), ("BrushRotation", Value::Real(190.0))], &[]);
    assert_eq!((b.spacing, b.angle, b.shape_dynamics.angle), (1.0, 100.0, Dynamic::controlled(Control::Direction)));
    assert!(mentions(&warnings, "ribbon"));
}

#[test]
fn a_random_flip_is_kept_on_the_side_it_flips() {
    let flips = |thickness| {
        let settings = vec![
            ("BrushUsePatternImage", Value::Int(1)),
            ("BrushPatternImageArray", references(&["a"])),
            ("BrushPatternReverseHorizontal", Value::Int(2)),
            ("BrushThickness", Value::Int(thickness)),
        ];
        let shape = one(settings, &[("a", archive(3, 2, &[10, 20, 30, 40, 50, 60]))]).0.shape_dynamics;
        (shape.enabled, shape.flip_x_jitter, shape.flip_y_jitter)
    };
    assert_eq!(flips(100), (true, true, false));
    // Narrowed across, the tip is stored a quarter turn round and its left and right are up and down.
    assert_eq!(flips(50), (true, false, true));
}

/// Twice as tall is half as wide at twice the size.
#[test]
fn a_thickness_over_100_stretches_the_tip() {
    let tip = |vertical| {
        let settings = vec![("BrushSize", Value::Int(40)), ("BrushThickness", Value::Int(200)), ("BrushVerticalThicknes", Value::Int(vertical))];
        let (b, warnings) = one(settings, &[]);
        assert!(mentions(&warnings, "stretched"), "{warnings:?}");
        (b.size, b.roundness, b.angle)
    };
    assert_eq!(tip(1), (80.0, 0.5, 90.0));
    assert_eq!(tip(0), (80.0, 0.5, 0.0));
}

#[test]
fn the_tip_image_is_its_darkness_times_its_opacity() {
    let tip = |path| vec![("BrushUsePatternImage", Value::Int(1)), ("BrushPatternImageArray", references(&[path]))];
    let image = [("a", archive(3, 2, &[0, 51, 255, 102, 0, 0]))];
    let (b, warnings) = one(tip("a"), &image);
    let tile = b.tip.bitmap().unwrap();
    assert_eq!((tile.width, tile.height), (3, 2));
    assert_eq!(tile.to_f32().iter().map(|v| (v * 255.0).round() as u8).collect::<Vec<_>>(), [0, 51, 255, 102, 0, 0]);
    assert_eq!(b.tip_name.as_deref(), Some("Ink"));
    assert!(mentions(&warnings, "reduced-size"));

    let (b, warnings) = one(tip("missing"), &image);
    assert!(matches!(*b.tip, TipShape::Round) && mentions(&warnings, "round tip"));
}

#[test]
fn a_tip_narrowed_across_is_stored_a_quarter_turn_round() {
    let settings = |vertical| {
        vec![
            ("BrushUsePatternImage", Value::Int(1)),
            ("BrushPatternImageArray", references(&["a"])),
            ("BrushThickness", Value::Int(50)),
            ("BrushVerticalThicknes", Value::Int(vertical)),
            ("BrushRotation", Value::Real(300.0)),
        ]
    };
    let image = [("a", archive(3, 2, &[10, 20, 30, 40, 50, 60]))];
    let levels = |b: &BrushSettings| b.tip.bitmap().unwrap().to_f32().iter().map(|v| (v * 255.0).round() as u8).collect::<Vec<_>>();
    let (down, _) = one(settings(1), &image);
    assert_eq!((down.angle, down.roundness), (300.0, 0.5));
    assert_eq!(levels(&down), [10, 20, 30, 40, 50, 60]);
    let (across, _) = one(settings(0), &image);
    // Clockwise: the left column, bottom to top, is the first row. The angle turns it back.
    assert_eq!((across.angle, across.roundness), (30.0, 0.5));
    assert_eq!(levels(&across), [40, 10, 50, 20, 60, 30]);
}

/// A tip narrowed across by next to nothing paints like the same tip not narrowed at all: storing it a
/// quarter turn round doesn't show. Narrowed to half, the mark is half as wide and as tall as before.
#[test]
fn a_turned_tip_paints_the_right_way_up() {
    use photocraft_paint::{Dab, render::BrushContext};
    let paint = |thickness: f64| {
        let settings = vec![
            ("BrushUsePatternImage", Value::Int(1)),
            ("BrushPatternImageArray", references(&["a"])),
            ("BrushThickness", Value::Real(thickness)),
            ("BrushVerticalThicknes", Value::Int(0)),
        ];
        // An L: heavy on the left and along the bottom.
        let tip: Vec<u8> = (0..256).map(|i| if i % 16 < 5 || i / 16 > 12 { 255 } else { 0 }).collect();
        let (b, _) = one(settings, &[("a", archive(16, 16, &tip))]);
        let centre = photocraft_geom::Point::new(64.0, 64.0);
        let dab = Dab { angle: b.angle.to_radians(), roundness: b.roundness, ..Dab::round(centre, 20.0, 1.0) };
        let mut marks = Vec::new();
        BrushContext::new(&b).rasterize(&dab, false, photocraft_geom::Rect::new(32, 32, 96, 96), &mut marks);
        marks
    };
    let (plain, turned, half) = (paint(100.0), paint(99.99), paint(50.0));
    let error = plain.iter().zip(&turned).map(|(a, b)| (a - b).abs()).sum::<f32>() / plain.iter().sum::<f32>();
    assert!(error < 0.05, "{error}");
    let extent = |marks: &[f32]| {
        let on = |at: usize| marks[at] > 0.5;
        ((0..64).filter(|x| (0..64).any(|y| on(y * 64 + x))).count(), (0..64).filter(|y| (0..64).any(|x| on(y * 64 + x))).count())
    };
    let (full, narrow) = (extent(&plain), extent(&half));
    assert!(narrow.0.abs_diff(full.0 / 2) <= 1 && narrow.1.abs_diff(full.1) <= 1, "{full:?} {narrow:?}");
}

#[test]
fn the_texture_keeps_its_settings() {
    let settings = |mode| {
        vec![
            ("TextureImage", references(&["t"])),
            ("TextureScale2", Value::Real(15.0)),
            ("TextureDensity", Value::Int(70)),
            ("TextureReverseDensity", Value::Int(1)),
            ("TextureForPlot", Value::Int(1)),
            ("TextureCompositeMode", Value::Int(mode)),
        ]
    };
    let image = [("t", archive(2, 1, &[255, 0]))];
    let (b, warnings) = one(settings(2), &image);
    let t = &b.texture;
    assert!(t.enabled && t.invert && t.each_tip);
    assert_eq!((t.scale, t.depth, t.mode), (0.15, 0.7, MaskMode::Subtract));
    assert_eq!(t.pattern.bitmap().unwrap().to_f32(), [1.0, 0.0]);
    assert!(!mentions(&warnings, "nearest"));
    let (b, warnings) = one(settings(4), &image);
    assert_eq!(b.texture.mode, MaskMode::LinearHeight);
    assert!(mentions(&warnings, "nearest"));
}

#[test]
fn folders_and_order_are_kept_and_brushes_share_an_image() {
    let tip = || vec![("BrushUsePatternImage", Value::Int(1)), ("BrushPatternImageArray", references(&["a", "b"]))];
    let r = read(&sut(
        &[
            Brush { name: "One", folder: "Wet", settings: tip() },
            Brush { name: "Two", folder: "", settings: tip() },
            Brush { name: " ", folder: "", settings: vec![] },
        ],
        &[("a", archive(1, 1, &[255]))],
    ));
    let seen: Vec<_> = r.presets.iter().map(|p| (p.name.as_str(), p.folder.join("/"), p.group.as_str())).collect();
    assert_eq!(seen, [("One", "Wet".to_string(), "Kit"), ("Two", String::new(), "Kit"), ("Brush 3", String::new(), "Kit")]);
    let data = |i: usize| r.presets[i].brush.tip.bitmap().unwrap().data.clone();
    assert!(std::sync::Arc::ptr_eq(&data(0), &data(1)));
    assert!(mentions(&r.warnings, "first of several tip images is used (2 of 3 brushes)"), "{:?}", r.warnings);
}

/// Nodes that contain each other end, instead of hanging or overflowing.
#[test]
fn looping_folders_end() {
    let id = |n: u8| Some(Value::Blob(vec![n; 16]));
    let node = |n: u8, next: u8, child: u8| vec![None, id(n), Some(Value::Text(format!("N{n}"))), Some(Value::Int(1)), id(next), id(child)];
    let bytes = database(&[
        ("Node", &["NodeUuid", "NodeName", "NodeVariantID", "NodeNextUuid", "NodeFirstChildUuid"], vec![node(1, 2, 2), node(2, 1, 1), node(3, 3, 3)]),
        ("Variant", &["VariantID"], vec![vec![None, Some(Value::Int(1))]]),
    ]);
    let r = read(&bytes);
    assert_eq!(r.presets.len(), 3);
    assert!(r.presets.iter().all(|p| p.folder.len() <= MAX_DEPTH));
}

#[test]
fn other_files_are_refused() {
    let err = |b: &[u8]| read_sut_with(b, "Kit", &Interrupt::NONE).unwrap_err();
    assert!(err(b"").contains("not a database"));
    assert!(err(&[0; 4096]).contains("not a database"));
    assert!(err(&database(&[("Other", &["a"], vec![])])).contains("no brushes"));
    assert!(err(&sut(&[], &[])).contains("no brushes"));
}

#[test]
fn a_cancelled_import_stops() {
    let bytes = sut(&[Brush { name: "Ink", ..Default::default() }], &[]);
    let (yes, quiet) = (|| true, |_: f32| {});
    assert!(read_sut_with(&bytes, "Kit", &Interrupt::new(&yes, &quiet)).is_err());
}

fn full_file() -> Vec<u8> {
    sut(
        &[Brush {
            name: "Ink",
            folder: "Wet",
            settings: vec![
                ("BrushSize", Value::Real(42.5)),
                ("BrushUsePatternImage", Value::Int(1)),
                ("BrushPatternImageArray", references(&["a"])),
                ("TextureImage", references(&["a"])),
                ("BrushSizeEffector", effector(16, [20, 0, 0, 0], [&RISING, &RISING])),
            ],
        }],
        &[("a", archive(4, 4, &[200; 16]))],
    )
}

/// Damage anywhere gives an error or a brush, never a crash or an endless read.
#[test]
fn damaged_files_never_crash() {
    let good = full_file();
    for end in (0..good.len()).step_by(37) {
        let _ = read_sut_with(&good[..end], "Kit", &Interrupt::NONE);
    }
    for at in 0..good.len() {
        for value in [0, 0x7f, 0xff] {
            let mut bad = good.clone();
            bad[at] = value;
            let _ = read_sut_with(&bad, "Kit", &Interrupt::NONE);
        }
    }
}

#[test]
fn damaged_packed_values_are_refused() {
    let Value::Blob(good) = effector(16, [0; 4], [&RISING, &RISING]) else { panic!("a packed value is a blob") };
    assert!(Effector::parse(&good).is_some());
    for end in 0..good.len() {
        assert_eq!(Effector::parse(&good[..end]), None, "{end}");
    }
    for at in 0..good.len() {
        for value in [0, 0x7f, 0x80, 0xff] {
            let mut bad = good.clone();
            bad[at] = value;
            let _ = Effector::parse(&bad).map(|e| dynamic(&e, &mut |_| {}));
        }
    }
    assert_eq!(first_reference(&[0xff; 64]), None);
    assert_eq!(first_reference(&[]), None);
}

#[test]
fn images_that_are_not_png_are_reported() {
    for data in [archive_of("thumbnail/thumbnail.png", b"GIF89a"), archive_of("other.png", b""), Value::Blob(vec![1; 2000])] {
        let settings = vec![("BrushUsePatternImage", Value::Int(1)), ("BrushPatternImageArray", references(&["a"]))];
        assert!(mentions(&one(settings, &[("a", data)]).1, "round tip"));
    }
}
