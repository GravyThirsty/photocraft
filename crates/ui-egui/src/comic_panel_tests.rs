//! The Comic Panel tool on the canvas (#34949): a drag draws a bordered panel, a drag with Cut chosen cuts the panel
//! under it, and the options and the Color Picker reach the commands.

use egui::{Key, Modifiers};
use photocraft_doc::{Layer, LayerId, ShapeStroke};
use serde_json::json;

use super::{border_of, confirm_color, options_bar, preview};
use crate::PhotocraftApp;
use crate::canvas::testing;
use crate::state::Tool;

/// A white 200 × 150 document with the Comic Panel tool.
fn app() -> Box<PhotocraftApp> {
    let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.run("file.new", json!({"width": 200, "height": 150, "background": "white"})).unwrap();
    app.sync_views();
    app.ui.tool = Tool::ComicPanel;
    app
}

fn drag(app: &mut PhotocraftApp, from: [f64; 2], to: [f64; 2]) {
    testing::press(app, from, Modifiers::NONE);
    testing::move_to(app, [f64::midpoint(from[0], to[0]), f64::midpoint(from[1], to[1])], Modifiers::NONE);
    testing::move_to(app, to, Modifiers::NONE);
    testing::release(app, to, Modifiers::NONE);
}

/// The panels, bottom first.
fn panels(app: &PhotocraftApp) -> Vec<&Layer> {
    app.session.active().unwrap().doc.layers.iter().filter(|l| photocraft_engine::panel_cmds::is_panel(l)).collect()
}

/// The left, top, right and bottom of each panel, in whole pixels, left to right then top to bottom.
fn boxes(app: &PhotocraftApp) -> Vec<[i64; 4]> {
    let mut out: Vec<_> = panels(app)
        .iter()
        .map(|l| {
            let (a, b, c, d) = l.vector_mask.as_ref().unwrap().path.curve_bounds().unwrap();
            [a, b, c, d].map(|v| v.round() as i64)
        })
        .collect();
    out.sort_unstable();
    out
}

fn past(app: &PhotocraftApp) -> usize {
    app.session.active().unwrap().history.past_len()
}

#[test]
fn a_drag_draws_a_panel_with_the_options_border() {
    let mut app = app();
    let before = past(&app);
    app.ui.tool_options.comic_panel_border = Some(ShapeStroke { width: 7.0, ..photocraft_engine::panel_cmds::default_border() });
    drag(&mut app, [20.0, 10.0], [180.0, 140.0]);
    assert_eq!(boxes(&app), [[20, 10, 180, 140]]);
    assert_eq!(border_of(panels(&app)[0]).map(|b| b.width), Some(7.0));
    assert_eq!(past(&app), before + 1, "one step");

    app.run("edit.undo", json!({})).unwrap();
    app.ui.tool_options.comic_panel_border = None;
    drag(&mut app, [20.0, 10.0], [180.0, 140.0]);
    assert_eq!(border_of(panels(&app)[0]), None, "no border when it is off");
}

#[test]
fn a_click_draws_nothing_and_escape_ends_a_drag() {
    let mut app = app();
    let before = past(&app);
    testing::press(&mut app, [50.0, 50.0], Modifiers::NONE);
    testing::release(&mut app, [50.0, 50.0], Modifiers::NONE);
    testing::press(&mut app, [50.0, 50.0], Modifiers::NONE);
    testing::move_to(&mut app, [120.0, 100.0], Modifiers::NONE);
    testing::key(&mut app, Key::Escape, Modifiers::NONE);
    testing::release(&mut app, [120.0, 100.0], Modifiers::NONE);
    assert_eq!(past(&app), before);
    assert!(panels(&app).is_empty());
}

#[test]
fn a_cut_leaves_the_gutter_of_its_direction() {
    let mut app = app();
    drag(&mut app, [20.0, 10.0], [180.0, 140.0]);
    app.ui.tool_options.comic_panel_cut = true;
    app.ui.tool_options.comic_panel_row_gutter = 20.0;
    app.ui.tool_options.comic_panel_column_gutter = 10.0;
    // Across, from outside the panel to outside it.
    drag(&mut app, [5.0, 75.0], [195.0, 75.0]);
    assert_eq!(boxes(&app), [[20, 10, 180, 65], [20, 85, 180, 140]]);
    // Down through the upper panel alone.
    drag(&mut app, [100.0, 5.0], [100.0, 70.0]);
    assert_eq!(boxes(&app), [[20, 10, 95, 65], [20, 85, 180, 140], [105, 10, 180, 65]]);
}

#[test]
fn a_cut_shows_where_the_panels_will_be_and_changes_nothing_yet() {
    let mut app = app();
    drag(&mut app, [20.0, 10.0], [180.0, 140.0]);
    let before = past(&app);
    let [a, b] = preview(&app, (100.0, 5.0).into(), (100.0, 145.0).into()).expect("the line crosses the panel");
    let mut x: Vec<_> = [a, b].iter().map(|p| p.curve_bounds().map(|(x0, _, x1, _)| (x0, x1)).unwrap()).collect();
    x.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(x, [(20.0, 92.5), (107.5, 180.0)], "the default column gutter is 15 px");
    assert!(preview(&app, (5.0, 5.0).into(), (5.0, 145.0).into()).is_none(), "nothing under the line");
    assert_eq!(past(&app), before);
}

#[test]
fn a_cut_beside_every_panel_says_so() {
    let mut app = app();
    app.ui.tool_options.comic_panel_cut = true;
    drag(&mut app, [20.0, 75.0], [180.0, 75.0]);
    assert!(app.ui.status_error);
    assert!(panels(&app).is_empty());
}

#[test]
fn contents_chooses_what_the_added_panel_starts_with() {
    for (copy, layers) in [(true, 1), (false, 0)] {
        let mut app = app();
        drag(&mut app, [20.0, 10.0], [180.0, 140.0]);
        let panel = panels(&app)[0].id;
        let st = app.session.active_mut().unwrap();
        let art = Layer::raster("Art", photocraft_color::PixelFormat::RGBA8);
        std::sync::Arc::make_mut(st.doc_mut()).layer_mut(panel).unwrap().children_mut().unwrap().push(art);
        app.ui.tool_options.comic_panel_cut = true;
        app.ui.tool_options.comic_panel_copy = copy;
        drag(&mut app, [100.0, 5.0], [100.0, 145.0]);
        let mut counts: Vec<_> = panels(&app).iter().map(|l| l.children().unwrap().len()).collect();
        counts.sort_unstable();
        assert_eq!(counts, [layers, 1], "copy {copy}");
    }
}

#[test]
fn the_color_picker_colors_the_next_border_or_the_panels() {
    let mut app = app();
    let red = craft::theme::Srgba::new(1.0, 0.0, 0.0, 1.0);
    confirm_color(&mut app, None, red).unwrap();
    drag(&mut app, [20.0, 10.0], [180.0, 140.0]);
    let color = |app: &PhotocraftApp| super::stroke::color_of(&border_of(panels(app)[0]).unwrap());
    assert_eq!(color(&app), red);

    let (doc, id) = (app.session.active().unwrap().doc.id, panels(&app)[0].id);
    let blue = craft::theme::Srgba::new(0.0, 0.0, 1.0, 1.0);
    confirm_color(&mut app, Some((doc, id)), blue).unwrap();
    assert_eq!(color(&app), blue);
    assert_eq!(border_of(panels(&app)[0]).unwrap().width, 4.0, "only the color changes");
    assert!(confirm_color(&mut app, Some((doc, LayerId(u64::MAX))), blue).is_err());
}

#[test]
fn the_options_bar_belongs_to_the_tool_alone() {
    let mut app = app();
    let ctx = egui::Context::default();
    for (tool, shown) in [(Tool::ComicPanel, true), (Tool::Frame, false)] {
        for cut in [false, true] {
            app.ui.tool_options.comic_panel_cut = cut;
            ctx.run_ui(egui::RawInput::default(), |ui| assert_eq!(options_bar(&mut app, ui, tool), shown)).textures_delta.clear();
        }
    }
}
