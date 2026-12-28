//! The defense for ranked battles. The game wants a layout and troops for it before anyone can
//! sign up, and explains that once. Until it's done, no other battle can be started either.

use std::ops::RangeInclusive;

use coc_game::Frame;

use crate::pixels::patches::patches;
use crate::scene::{Area, Place, Scene, Text, left, right, share};
use crate::text::lettering::{Lettering, UNITS};

/// The button for it in the battle window.
const BUTTON: Place = left(471.6, 133.0);
/// The sign on the card of the usual battles. It's blue, and gray while they're locked.
const SIGN: Place = left(296.6, 122.3);
/// An orange arrow shows where to tap: how wide and high it is in units while it bounces, how far
/// below its tip to tap, and how far it moves up and down.
const ARROW: (RangeInclusive<f64>, RangeInclusive<f64>) = (62.0..=82.0, 48.0..=80.0);
const UNDER: f64 = 18.0;
const MOVES: f64 = 16.0;

/// Where the layouts are, one beside the other. Those that can be used are green, and at least this
/// large. The one that's used says so, and grows a bit when it's chosen.
const LAYOUTS: Area = Area::new(left(0.0, 170.0), right(0.0, 345.0));
const LAYOUT: f64 = 60.0;
const USED: (&str, RangeInclusive<f64>) = ("Active layout", 16.5..=18.0);
const FIT: f32 = 0.75;
const USES: Area = Area::new(left(100.0, 180.0), right(100.0, 195.0));

/// Over the troops to choose from, once they're open.
const TROOPS: Text<'static> = Text::at("Elixir Troops", left(125.0, 376.1), 13.75);
/// A Dragon, which takes 20 places, and a Barbarian for each one that's left. They're gray if there
/// isn't enough room.
const DRAGON: Place = left(533.0, 425.0);
const BARBARIAN: Place = left(90.0, 425.0);
const CARD: f64 = 20.0;

/// Where an arrow points, if there's one.
pub fn arrow(frame: &Frame) -> Option<(f64, f64)> {
    let (w, h) = (frame.width, frame.height);
    let unit = h as f64 / UNITS;
    let pixels = frame.pixels.chunks_exact(3);
    let orange: Vec<bool> = pixels.map(|p| is_orange([p[0], p[1], p[2]])).collect();
    let found = patches(&orange, w, h).into_iter().find(|patch| {
        let (wide, high) = (patch.right - patch.left, patch.bottom - patch.top);
        let across = |part: f64| {
            let row = (patch.top + (part * high as f64) as usize) * w;
            let row = &orange[row + patch.left..row + patch.right];
            row.iter().filter(|orange| **orange).count() as f64 / wide as f64
        };
        // Its shaft, its head and its tip.
        ARROW.0.contains(&(wide as f64 / unit))
            && ARROW.1.contains(&(high as f64 / unit))
            && (0.45..0.75).contains(&across(0.25))
            && across(0.5) > 0.8
            && across(0.9) < 0.3
    })?;
    let x = (found.left + found.right) as f64 / 2.0;
    Some((x, found.bottom as f64 + UNDER * unit))
}

/// Whether the battle window's arrow points at the button for the defense.
pub fn are_missing(frame: &Frame) -> bool {
    let unit = frame.height as f64 / UNITS;
    let button = BUTTON.on(frame);
    arrow(frame).is_some_and(|(x, y)| {
        (x - button.0).abs() < MOVES * unit && (y - button.1).abs() < MOVES * unit
    })
}

/// Whether the game even lets nobody start a usual battle until then.
pub fn block(frame: &Frame) -> bool {
    let is_blue = |[r, _, b]: [u8; 3]| b > r.saturating_add(60);
    are_missing(frame) && share(frame, SIGN, 8.0, is_blue) < 0.1
}

/// Which layout to tap so there's one for the defense. `None` if there is, or if none can be used.
pub fn layout(frame: &Frame, lettering: &Lettering) -> Option<(f64, f64)> {
    let scene = Scene::new(frame, lettering);
    if scene.search_sizes(USED.0, USED.1, USES, FIT).is_some() {
        return None;
    }
    let (w, h) = (frame.width, frame.height);
    let ((_, from), (_, to)) = (LAYOUTS.from.on(frame), LAYOUTS.to.on(frame));
    let rows = from as usize..to as usize;
    let is_grass = |[r, g, b]: [u8; 3]| g > 120 && g > b.saturating_add(70) && r < g;
    let green: Vec<bool> = (0..w * h)
        .map(|i| rows.contains(&(i / w)) && is_grass(frame.pixel(i % w, i / w)))
        .collect();
    let least = LAYOUT * scene.unit;
    let mut all = patches(&green, w, h).into_iter();
    let found = all.find(|patch| {
        (patch.right - patch.left) as f64 > least && (patch.bottom - patch.top) as f64 > least
    })?;
    Some((
        (found.left + found.right) as f64 / 2.0,
        (found.top + found.bottom) as f64 / 2.0,
    ))
}

/// Which troop to tap next, or that there are enough. `None` if none can be chosen now.
pub fn next_troop(frame: &Frame, lettering: &Lettering) -> Option<Option<(f64, f64)>> {
    if !Scene::new(frame, lettering).shows(&TROOPS) {
        return None;
    }
    let is_colored = |[r, g, b]: [u8; 3]| r.max(g).max(b) - r.min(g).min(b) > 60;
    let mut troops = [DRAGON, BARBARIAN].into_iter();
    let fits = troops.find(|troop| share(frame, *troop, CARD, is_colored) > 0.3);
    Some(fits.map(|troop| troop.on(frame)))
}

/// It glows, up to yellow.
fn is_orange([r, g, b]: [u8; 3]) -> bool {
    r > 235 && g > 120 && b < 120
}
