//! The public CC0 brush file the `.sut` importer was derived from: `SAH_BrushSmear.sut` in
//! <https://github.com/MCMaricopaAZ/Brushes> at commit `3d206ece05e1efc12a048f9759f1abca1841abb5`,
//! SHA-256 `f1422a7cf275aa7d8567909c6cd80b2eef2fb481d61873e075aec781a5f9a601`. It is not bundled.
//! `SUT_SAMPLE=<file> cargo test -p photocraft-io --test it -- sut_sample::`; without the file the
//! test does nothing.

use photocraft_paint::{Control, MaskMode, TipShape};

#[test]
fn the_public_sample_imports() {
    let Some(path) = std::env::var_os("SUT_SAMPLE") else {
        eprintln!("skipped: SUT_SAMPLE is not set");
        return;
    };
    let bytes = std::fs::read(path).unwrap();
    let r = photocraft_io::sut_map::read_sut_with(&bytes, "Smear", &photocraft_raster::Interrupt::NONE).unwrap();
    for w in &r.warnings {
        eprintln!("{w}");
    }
    let [preset] = r.presets.as_slice() else { panic!("one brush, got {}", r.presets.len()) };
    let b = &preset.brush;
    eprintln!("{:?} in {:?}", preset.name, preset.folder);
    assert_eq!((b.size, b.opacity, b.flow, b.hardness, b.spacing), (400.0, 0.77, 0.46, 1.0, 0.01));
    // The file's gap is 0.1 %, closer than PhotoCraft spaces marks.
    assert!(b.aliased);
    // Narrowed across to 48 %, so the 122×300 tip lies on its side and the angle turns it back.
    assert_eq!((b.roundness, b.angle), (0.48, 270.0));
    let TipShape::Sampled(tip) = &*b.tip else { panic!("an image tip") };
    assert_eq!((tip.width, tip.height), (300, 122));
    let (size, flow) = (b.shape_dynamics.size, b.transfer.flow);
    assert_eq!((size.control, size.minimum), (Control::PenPressure, 0.2));
    assert_eq!(flow.control, Control::PenPressure);
    assert!((flow.curve.eval(0.807) - 0.137).abs() < 0.01, "{}", flow.curve.eval(0.807));
    assert_eq!(b.shape_dynamics.angle.jitter, 0.02);
    let t = &b.texture;
    assert!(t.enabled && t.invert && !t.each_tip);
    assert_eq!((t.scale, t.depth, t.mode), (0.15, 0.97, MaskMode::LinearHeight));
    assert_eq!(t.pattern.bitmap().map(|p| (p.width, p.height)), Some((300, 300)));
}
