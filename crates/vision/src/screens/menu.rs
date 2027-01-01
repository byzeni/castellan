//! What's below the village once a building is selected: its name and its buttons.

use std::ops::RangeInclusive;

use coc_game::Frame;

use crate::scene::{Area, Scene, Text, left, middle, right};
use crate::text::lettering::Lettering;

/// The name of what's selected.
const NAME: Text<'static> = Text::at("", middle(0.0, 434.7), 22.0);
/// Where buttons can say something, and in which sizes: the game shrinks long words until they
/// fit.
const BUTTONS: Area = Area::new(left(0.0, 529.0), right(0.0, 543.0));
const SIZES: RangeInclusive<f64> = 10.0..=14.25;
/// What's over a helper who has worked today or still does, in the font of signs.
const ASLEEP: [&str; 2] = ["Available in:", "Boost left:"];
const ASLEEP_SIZE: f64 = 16.0;
const ASLEEP_AT: Area = Area::new(left(0.0, 461.0), right(0.0, 467.0));
/// The middle of the buttons themselves.
const MIDDLE: f64 = 502.0;
/// How well a text has to fit, from -1 to 1.
const FIT: f32 = 0.75;

/// Whether a building of this name is selected. Most say their level, too.
pub fn is_selected(frame: &Frame, lettering: &Lettering, name: &str) -> bool {
    let scene = Scene::new(frame, lettering);
    // The level isn't known, so the name can be anywhere left of the middle.
    let level = scene.wide(&NAME.says(" (Level 88)")) / 2.0;
    let name = NAME.says(name).plus(-level / 2.0, 0.0);
    scene.shows(&name.off(level / 2.0 + 3.0, 3.0))
}

/// Where to tap a button of the building that's selected, by what it says.
pub fn button(frame: &Frame, lettering: &Lettering, text: &str) -> Option<(f64, f64)> {
    let scene = Scene::new(frame, lettering);
    let best = scene.search_sizes(text, SIZES, BUTTONS, FIT)?;
    Some((best.at.0, MIDDLE * scene.unit))
}

/// Whether a helper of the hut that's selected has worked today, or still does. They have no button
/// then.
pub fn is_asleep(frame: &Frame, signs: &Lettering) -> bool {
    let scene = Scene::new(frame, signs);
    let says = |text: &str| scene.search(text, ASLEEP_SIZE, ASLEEP_AT, FIT).is_some();
    ASLEEP.into_iter().any(says)
}
