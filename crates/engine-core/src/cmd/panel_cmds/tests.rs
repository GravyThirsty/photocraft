use super::*;
use photocraft_doc::Knot;

fn session() -> Session {
    let mut s = crate::session();
    s.execute("file.new", json!({"width": 800, "height": 600})).unwrap();
    s
}

fn doc(s: &Session) -> &Document {
    &s.active().unwrap().doc
}

fn panel(s: &mut Session, p: Value) -> LayerId {
    LayerId(s.execute("layer.panel.new", p).unwrap()["layer"].as_u64().unwrap())
}

fn square(s: &mut Session) -> LayerId {
    panel(s, json!({"x": 100, "y": 100, "width": 400, "height": 300}))
}

/// Paint the active layer black.
fn ink(s: &mut Session) {
    let id = s.active().unwrap().active_layer.unwrap();
    s.edit("Ink", |doc, _| {
        let canvas = doc.bounds();
        doc.layer_mut(id).unwrap().surface_mut().unwrap().fill_rect(canvas, &[0.0, 0.0, 0.0, 1.0]);
        Ok(())
    })
    .unwrap();
}

fn path_of(s: &Session, id: LayerId) -> &Path {
    &doc(s).layer(id).unwrap().vector_mask.as_ref().unwrap().path
}

fn bounds(s: &Session, id: LayerId) -> [f64; 4] {
    let (a, b, c, d) = path_of(s, id).curve_bounds().unwrap();
    [a, b, c, d].map(|v| (v * 1000.0).round() / 1000.0)
}

fn ids(v: &Value) -> Vec<LayerId> {
    v["panels"].as_array().unwrap().iter().map(|p| LayerId(p["layer"].as_u64().unwrap())).collect()
}

fn steps(s: &Session) -> usize {
    s.active().unwrap().history.entries().len()
}

/// The names in the Layers panel's order, top first.
fn listed(s: &Session) -> Vec<String> {
    doc(s).walk().iter().rev().map(|(_, _, l)| l.name.clone()).collect()
}

fn alpha(s: &Session, x: i32, y: i32) -> f32 {
    photocraft_compose::flatten(doc(s)).get(x, y)[3]
}

#[test]
fn a_new_panel_is_a_bordered_group_with_an_outline() {
    let mut s = session();
    let before = steps(&s);
    let id = square(&mut s);
    assert_eq!(steps(&s), before + 1);
    let l = doc(&s).layer(id).unwrap();
    assert!(is_panel(l) && l.children().unwrap().is_empty() && l.name == "Panel 1", "{}", l.name);
    let border = border_of(l).unwrap();
    assert_eq!((border.width, border.align), (DEFAULT_BORDER, StrokeAlign::Inside));
    assert_eq!(bounds(&s, id), [100.0, 100.0, 500.0, 400.0]);
    assert_eq!(s.active().unwrap().active_layer, Some(id));
    s.execute("edit.undo", json!({})).unwrap();
    assert!(doc(&s).layer(id).is_none());
}

#[test]
fn a_new_layer_goes_inside_the_active_panel_and_a_new_panel_beside_it() {
    let mut s = session();
    let first = square(&mut s);
    s.execute("layer.new.layer", json!({})).unwrap();
    let art = s.active().unwrap().active_layer.unwrap();
    assert_eq!(panel_of(doc(&s), art), Some(first));
    let second = square(&mut s);
    assert_eq!(doc(&s).path_of(second).unwrap().len(), 1);
    assert_eq!(doc(&s).layer(second).unwrap().name, "Panel 2");
}

#[test]
fn a_panel_without_a_border_or_with_its_own() {
    let mut s = session();
    let plain = panel(&mut s, json!({"x": 0, "y": 0, "width": 50, "height": 50, "stroke": null}));
    assert!(border_of(doc(&s).layer(plain).unwrap()).is_none());
    let thick = panel(&mut s, json!({"x": 0, "y": 0, "width": 50, "height": 50, "stroke": {"width": 9}, "name": "Top"}));
    let l = doc(&s).layer(thick).unwrap();
    // What the parameters leave out comes from the default border.
    assert_eq!((border_of(l).unwrap().width, border_of(l).unwrap().align, l.name.as_str()), (9.0, StrokeAlign::Inside, "Top"));
}

#[test]
fn bad_outlines_and_numbers_are_refused_without_a_history_step() {
    let mut s = session();
    let id = square(&mut s);
    let before = steps(&s);
    for p in [
        json!({}),
        json!({"x": 0, "y": 0, "width": 0, "height": 5}),
        json!({"x": 2147483647, "y": 0, "width": 5, "height": 5}),
        json!({"path": {"subpaths": []}}),
        json!({"path": {"subpaths": [{"knots": [[0, 0], [50, 0]]}]}}),
        json!({"path": {"subpaths": [{"closed": false, "knots": [[0, 0], [50, 0], [50, 50]]}]}}),
        json!({"path": {"subpaths": [{"knots": [[0, 0], [50, 0], [50, 50]]}, {"knots": [[0, 0], [50, 0], [50, 50]]}]}}),
        json!({"x": 0, "y": 0, "width": 5, "height": 5, "stroke": {"width": 1001}}),
        json!({"x": 0, "y": 0, "width": 5, "height": 5, "name": 3}),
    ] {
        assert!(s.execute("layer.panel.new", p.clone()).is_err(), "{p}");
    }
    for p in [
        json!({"from": [0, 0], "to": [0, 0]}),
        json!({"from": [0, 0]}),
        json!({"from": [0, 0], "to": [1e300, 5]}),
        json!({"from": [0, 20], "to": [800, 20]}),
        json!({"from": [0, 200], "to": [800, 200], "rowGutter": -1}),
        json!({"from": [0, 200], "to": [800, 200], "rowGutter": 500}),
        json!({"from": [0, 200], "to": [800, 200], "content": "move"}),
    ] {
        assert!(s.execute("layer.panel.split", p.clone()).is_err(), "{p}");
    }
    for p in [json!({}), json!({"rows": 0}), json!({"rows": 21}), json!({"columns": 3, "columnGutter": 200}), json!({"rows": 2.5})] {
        assert!(s.execute("layer.panel.divide", p.clone()).is_err(), "{p}");
    }
    assert!(s.execute("layer.panel.set", json!({})).is_err());
    assert_eq!(steps(&s), before);
    assert_eq!(bounds(&s, id), [100.0, 100.0, 500.0, 400.0]);
}

#[test]
fn a_level_cut_leaves_the_row_gutter() {
    let mut s = session();
    let id = square(&mut s);
    let before = steps(&s);
    // Drawn right to left and shorter than the panel: the cut still runs all the way across.
    let r = s.execute("layer.panel.split", json!({"from": [320, 250], "to": [280, 250], "rowGutter": 20, "columnGutter": 7})).unwrap();
    let parts = ids(&r);
    assert_eq!(parts[0], id);
    assert_eq!(bounds(&s, parts[0]), [100.0, 100.0, 500.0, 240.0]);
    assert_eq!(bounds(&s, parts[1]), [100.0, 260.0, 500.0, 400.0]);
    assert_eq!(steps(&s), before + 1);
    assert_eq!(listed(&s)[..2], ["Panel 1", "Panel 2"]);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(bounds(&s, id), [100.0, 100.0, 500.0, 400.0]);
    assert!(doc(&s).layer(parts[1]).is_none());
}

#[test]
fn an_upright_cut_leaves_the_column_gutter_left_part_first() {
    let mut s = session();
    let id = square(&mut s);
    for (from, to) in [([300, 0], [300, 600]), ([300, 600], [300, 0])] {
        let r = s.execute("layer.panel.split", json!({"layer": id.0, "from": from, "to": to, "rowGutter": 20, "columnGutter": 8})).unwrap();
        let parts = ids(&r);
        assert_eq!(bounds(&s, parts[0]), [100.0, 100.0, 296.0, 400.0]);
        assert_eq!(bounds(&s, parts[1]), [304.0, 100.0, 500.0, 400.0]);
        s.execute("edit.undo", json!({})).unwrap();
    }
}

#[test]
fn a_slanted_cut_keeps_its_gutter_measured_across_the_cut() {
    let mut s = session();
    square(&mut s);
    let r = s.execute("layer.panel.split", json!({"from": [100, 200], "to": [500, 300], "rowGutter": 20})).unwrap();
    let parts = ids(&r);
    let edge =
        |id: LayerId, x: f64| path_of(&s, id).subpaths[0].knots.iter().map(|k| k.anchor).filter(|a| (a.x - x).abs() < 1e-6).map(|a| a.y).collect::<Vec<_>>();
    let above = edge(parts[0], 100.0).into_iter().fold(f64::MIN, f64::max);
    let below = edge(parts[1], 100.0).into_iter().fold(f64::MAX, f64::min);
    // The upright distance times the cosine of the slant.
    let across = (below - above) * 400.0 / 400f64.hypot(100.0);
    assert!((across - 20.0).abs() < 1e-6, "{across}");
}

#[test]
fn a_cut_copies_the_artwork_into_both_parts_or_leaves_the_new_one_empty() {
    let mut s = session();
    let id = square(&mut s);
    s.execute("layer.new.layer", json!({"name": "Ink"})).unwrap();
    ink(&mut s);
    // With a layer inside the panel active, the cut still takes the panel around it.
    let r = s.execute("layer.panel.split", json!({"from": [100, 250], "to": [500, 250]})).unwrap();
    let copy = ids(&r)[1];
    let kids = |s: &Session, id| doc(s).layer(id).unwrap().children().unwrap().to_vec();
    let (a, b) = (kids(&s, id), kids(&s, copy));
    assert_eq!((a.len(), b.len()), (1, 1));
    assert_ne!(a[0].id, b[0].id);
    assert_eq!(a[0].surface(), b[0].surface());
    s.execute("edit.undo", json!({})).unwrap();
    let r = s.execute("layer.panel.split", json!({"layer": id.0, "from": [100, 250], "to": [500, 250], "content": "empty"})).unwrap();
    assert_eq!((kids(&s, id).len(), kids(&s, ids(&r)[1]).len()), (1, 0));
}

#[test]
fn a_curved_outline_stays_curved_on_both_sides_of_a_cut() {
    let mut s = session();
    let k = 55.228_474_983;
    let knot = |x: f64, y: f64, dx: f64, dy: f64| json!({"anchor": [x, y], "in": [x - dx, y - dy], "out": [x + dx, y + dy], "smooth": true});
    let circle =
        json!({"subpaths": [{"knots": [knot(200.0, 100.0, k, 0.0), knot(300.0, 200.0, 0.0, k), knot(200.0, 300.0, -k, 0.0), knot(100.0, 200.0, 0.0, -k)]}]});
    panel(&mut s, json!({"path": circle}));
    let r = s.execute("layer.panel.split", json!({"from": [0, 170], "to": [400, 170], "rowGutter": 0})).unwrap();
    let parts = ids(&r);
    assert_eq!(bounds(&s, parts[0])[1..], [100.0, bounds(&s, parts[0])[2], 170.0]);
    assert_eq!(bounds(&s, parts[1]), [100.0, 170.0, 300.0, 300.0]);
    for id in parts {
        let sub = &path_of(&s, id).subpaths[0];
        assert!(sub.closed && sub.knots.iter().any(|k: &Knot| k.smooth));
        for seg in sub.segments().iter().filter(|g| g[0] != g[1] || g[2] != g[3]) {
            for i in 0..=10 {
                let p = photocraft_vector::edit::eval(seg, f64::from(i) / 10.0);
                let r = (p.x - 200.0).hypot(p.y - 200.0);
                assert!((r - 100.0).abs() < 0.05, "{r}");
            }
        }
    }
}

#[test]
fn a_cut_through_a_corner_leaves_no_stray_points() {
    let mut s = session();
    panel(&mut s, json!({"x": 0, "y": 0, "width": 200, "height": 200}));
    let r = s.execute("layer.panel.split", json!({"from": [0, 0], "to": [200, 200], "rowGutter": 0})).unwrap();
    for id in ids(&r) {
        assert_eq!(path_of(&s, id).subpaths[0].knots.len(), 3);
    }
}

#[test]
fn a_cut_that_would_leave_pieces_of_a_panel_is_refused() {
    let mut s = session();
    // A U: a level cut across the arms would leave two separate tops.
    panel(&mut s, json!({"path": {"subpaths": [{"knots": [[0, 0], [100, 0], [100, 200], [200, 200], [200, 0], [300, 0], [300, 300], [0, 300]]}]}}));
    let e = s.execute("layer.panel.split", json!({"from": [0, 100], "to": [300, 100]})).unwrap_err().to_string();
    assert!(e.contains("more than twice"), "{e}");
    s.execute("layer.panel.split", json!({"from": [0, 250], "to": [300, 250], "rowGutter": 10})).unwrap();
}

#[test]
fn dividing_makes_equal_panels_in_reading_order() {
    let mut s = session();
    let id = square(&mut s);
    let before = steps(&s);
    let r = s.execute("layer.panel.divide", json!({"rows": 2, "columns": 3, "rowGutter": 20, "columnGutter": 5})).unwrap();
    let parts = ids(&r);
    assert_eq!((parts.len(), parts[0], steps(&s)), (6, id, before + 1));
    let all: Vec<_> = parts.iter().map(|p| bounds(&s, *p)).collect();
    assert_eq!(all[0], [100.0, 100.0, 230.0, 240.0]);
    assert_eq!(all[1], [235.0, 100.0, 365.0, 240.0]);
    assert_eq!(all[5], [370.0, 260.0, 500.0, 400.0]);
    let names: Vec<String> = (1..=6).map(|n| format!("Panel {n}")).collect();
    assert_eq!(listed(&s)[..6], names);
}

#[test]
fn a_slanted_panel_divides_inside_its_own_outline() {
    let mut s = session();
    panel(&mut s, json!({"path": {"subpaths": [{"knots": [[0, 0], [400, 0], [300, 300], [0, 300]]}]}}));
    let r = s.execute("layer.panel.divide", json!({"columns": 2, "columnGutter": 10})).unwrap();
    let parts = ids(&r);
    assert_eq!(bounds(&s, parts[0]), [0.0, 0.0, 195.0, 300.0]);
    let right = &path_of(&s, parts[1]).subpaths[0];
    assert!(right.knots.iter().any(|k| k.anchor == Point::new(300.0, 300.0)));
}

#[test]
fn editing_a_panel_leaves_its_artwork_alone() {
    let mut s = session();
    let id = square(&mut s);
    s.execute("layer.new.layer", json!({})).unwrap();
    ink(&mut s);
    let art = s.active().unwrap().active_layer.unwrap();
    let before = doc(&s).layer(art).unwrap().clone();
    let r = s
        .execute(
            "layer.panel.set",
            json!({"stroke": {"width": 12}, "path": {"subpaths": [{"knots": [[0, 0], [300, 0], [250, 300], [0, 300]]}]}, "name": "Splash"}),
        )
        .unwrap();
    assert_eq!((r["layer"].as_u64(), r["name"].as_str(), r["layers"].as_u64()), (Some(id.0), Some("Splash"), Some(1)));
    assert_eq!(border_of(doc(&s).layer(id).unwrap()).unwrap().width, 12.0);
    assert_eq!(bounds(&s, id), [0.0, 0.0, 300.0, 300.0]);
    assert_eq!(doc(&s).layer(art).unwrap(), &before);
    s.execute("layer.panel.set", json!({"stroke": null})).unwrap();
    assert!(border_of(doc(&s).layer(id).unwrap()).is_none());
}

#[test]
fn a_locked_panel_is_not_cut_or_changed() {
    let mut s = session();
    let id = square(&mut s);
    s.edit("Lock", |doc, _| {
        doc.layer_mut(id).unwrap().locks.all = true;
        Ok(())
    })
    .unwrap();
    let before = steps(&s);
    assert!(s.execute("layer.panel.split", json!({"from": [100, 250], "to": [500, 250]})).is_err());
    assert!(s.execute("layer.panel.divide", json!({"rows": 2})).is_err());
    assert!(s.execute("layer.panel.set", json!({"stroke": null})).is_err());
    assert_eq!((steps(&s), bounds(&s, id)), (before, [100.0, 100.0, 500.0, 400.0]));
}

#[test]
fn a_cut_inside_a_group_stays_in_it() {
    let mut s = session();
    let id = square(&mut s);
    s.execute("layer.groupLayers", json!({})).unwrap();
    let r = s.execute("layer.panel.divide", json!({"layer": id.0, "rows": 3})).unwrap();
    let paths: Vec<_> = ids(&r).iter().map(|p| doc(&s).path_of(*p).unwrap()).collect();
    assert!(paths.iter().all(|p| p.len() == 2 && p[0] == paths[0][0]));
    assert_eq!(paths.iter().map(|p| p[1]).collect::<Vec<_>>(), [2, 1, 0]);
}

#[test]
fn frames_and_plain_groups_are_not_panels() {
    let mut s = session();
    let frame = s.execute("layer.new.frame", json!({"x": 0, "y": 0, "width": 50, "height": 50})).unwrap()["layer"].as_u64().unwrap();
    assert!(!is_panel(doc(&s).layer(LayerId(frame)).unwrap()));
    assert!(s.execute("layer.panel.info", json!({"layer": frame})).is_err());
    assert!(!is_panel(&Layer::group("Group", vec![])));
}

#[test]
fn artwork_shows_only_inside_the_panels() {
    let mut s = crate::session();
    s.execute("file.new", json!({"width": 80, "height": 80, "background": "transparent"})).unwrap();
    panel(&mut s, json!({"x": 10, "y": 10, "width": 60, "height": 60, "stroke": {"width": 2}}));
    s.execute("layer.new.layer", json!({})).unwrap();
    ink(&mut s);
    s.execute("layer.panel.split", json!({"from": [10, 40], "to": [70, 40], "rowGutter": 10})).unwrap();
    let got: Vec<f32> = [(5, 20), (40, 20), (40, 40), (40, 60), (75, 60)].map(|(x, y)| alpha(&s, x, y)).to_vec();
    assert_eq!(got, [0.0, 1.0, 0.0, 1.0, 0.0]);
}

#[test]
fn a_point_finds_the_topmost_visible_panel_that_holds_it() {
    let mut s = session();
    let below = square(&mut s);
    let above = panel(&mut s, json!({"x": 300, "y": 200, "width": 400, "height": 300}));
    let at = |s: &Session, x: f64, y: f64| panel_at(doc(s), Point::new(x, y));
    assert_eq!(at(&s, 150.0, 150.0), Some(below));
    assert_eq!(at(&s, 400.0, 300.0), Some(above), "the upper one where they overlap");
    assert_eq!(at(&s, 50.0, 50.0), None, "no panel there");
    s.execute("layer.setProps", json!({"layer": above.0, "visible": false})).unwrap();
    assert_eq!(at(&s, 400.0, 300.0), Some(below), "a hidden panel is passed over");
}

#[test]
fn info_gives_a_path_that_makes_the_same_panel() {
    let mut s = session();
    let id = square(&mut s);
    let info = s.execute("layer.panel.info", json!({"layer": id.0})).unwrap();
    let twin = panel(&mut s, json!({"path": info["path"]}));
    assert_eq!(path_of(&s, twin), path_of(&s, id));
}
