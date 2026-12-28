//! Setting the defense for ranked battles on real screens. Skipped without `data/`.

mod common;

use coc_game::Frame;
use coc_vision::Lettering;
use coc_vision::pixels::resize;
use coc_vision::screens::defenses::{are_missing, arrow, block, layout, next_troop};

#[test]
fn follows_the_arrow_until_its_done() {
    let root = common::root();
    let folder = root.join("data/screens/introductions");
    let font = std::fs::read(root.join("data/assets/font/Supercell-Magic.ttf"));
    let (Ok(font), true) = (font, folder.join("defenses.png").exists()) else {
        return;
    };
    let lettering = Lettering::new(font).unwrap();
    // Where it points in shares of the height, and whether it's for the defense and blocks others.
    let steps = [
        ("defenses", Some((0.737, 0.215)), true, true),
        ("arrow-alone", Some((0.737, 0.215)), true, true),
        ("arrow-optional", Some((0.737, 0.215)), true, false),
        ("arrow-layout", Some((0.889, 0.35)), false, false),
        ("arrow-troops", Some((0.889, 0.80)), false, false),
        ("arrow-join", Some((0.774, 0.75)), false, false),
        ("troops-chosen", None, false, false),
        ("troops-open", None, false, false),
    ];
    let dragon = Some(Some((0.833, 0.664)));
    let troops = [
        ("troops-open", dragon),
        ("troops-full", Some(None)),
        ("troops-chosen", None),
        ("arrow-troops", None),
    ];
    for (w, h) in [(1600, 900), (1280, 720), (1920, 1080)] {
        let open = |name: &str| {
            let frame = common::read(&folder.join(format!("{name}.png")));
            let pixels = resize::shrink(&frame, (frame.width, frame.height), (w, h));
            Frame::new(w, h, pixels)
        };
        let close = |at: Option<(f64, f64)>, to: Option<(f64, f64)>| match (at, to) {
            (Some((x, y)), Some((a, b))) => {
                (x / h as f64 - a).abs() < 0.03 && (y / h as f64 - b).abs() < 0.05
            }
            (at, to) => at.is_none() && to.is_none(),
        };
        for (name, at, missing, blocks) in steps {
            let frame = open(name);
            assert!(close(arrow(&frame), at), "{name} {h} {:?}", arrow(&frame));
            assert_eq!(are_missing(&frame), missing, "{name} {h}");
            assert_eq!(block(&frame), blocks, "{name} {h}");
        }
        for (name, expected) in troops {
            let next = next_troop(&open(name), &lettering);
            assert_eq!(next.is_some(), expected.is_some(), "{name} {h}");
            let (next, expected) = (next.flatten(), expected.flatten());
            assert!(close(next, expected), "{name} {h} {next:?}");
        }
    }
}

/// The arrow doesn't always point at a layout first, although it takes one.
#[test]
fn knows_which_layout_to_use() {
    let root = common::root();
    let folder = root.join("data/screens");
    let font = std::fs::read(root.join("data/assets/font/Supercell-Magic.ttf"));
    let (Ok(font), true) = (font, folder.join("introductions/defenses.png").exists()) else {
        return;
    };
    let lettering = Lettering::new(font).unwrap();
    let at = |name: &str| {
        let frame = common::read(&folder.join(format!("{name}.png")));
        let high = frame.height as f64;
        layout(&frame, &lettering).map(|(x, y)| (x / high, y / high))
    };
    let near = |at: Option<(f64, f64)>, x: f64| {
        at.is_some_and(|(a, b)| (a - x).abs() < 0.06 && (0.33..0.48).contains(&b))
    };
    assert!(near(at("introductions/arrow-layout"), 0.889));
    for several in ["capital/rk9", "capital/rk10", "capital/rk11"] {
        assert!(near(at(several), 1.283), "{several} {:?}", at(several));
    }
    for used in [
        "introductions/arrow-troops",
        "introductions/troops-chosen",
        "capital/rk12",
        "capital/rk17",
    ] {
        assert_eq!(at(used), None, "{used}");
    }
}

/// Nothing else is mistaken for it.
#[test]
fn nothing_else_blocks_battles() {
    let Ok(folders) = std::fs::read_dir(common::root().join("data/screens")) else {
        return;
    };
    let folders = folders.flatten().map(|folder| folder.path());
    let other = |folder: &std::path::PathBuf| {
        !folder.ends_with("introductions") && !folder.ends_with("play")
    };
    let folders = folders.filter(other);
    let files = folders.filter_map(|folder| std::fs::read_dir(folder).ok());
    for file in files.flatten().flatten().map(|file| file.path()) {
        if file.extension().is_some_and(|kind| kind == "png") {
            // On another account the game explains it, too.
            let own = ["rk5", "rk6", "rk7", "rk13"].map(|name| format!("capital/{name}.png"));
            let own = own.iter().any(|own| file.ends_with(own));
            let missing = are_missing(&common::read(&file));
            assert_eq!(missing, own, "{}", file.display());
        }
    }
}
