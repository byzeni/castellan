//! The list of accounts to switch between. Names can be in any language and
//! aren't in the game's font, so they aren't read. An account is recognized by
//! the picture of its card.

use coc_game::Frame;

use crate::pixels::resize::shrink;
use crate::scene::{Scene, Text, middle, share};
use crate::text::lettering::Lettering;

/// The game sizes the list by the screen's density, and on large ones it's in a panel at the
/// side. So everything is measured from a card itself: in units, of which
/// it's `HIGH` high, or in shares of its width.
const HIGH: f64 = 93.3;
/// In shares of the width: a column where cards have nothing on them, between the names and the league.
const EMPTY: f64 = 0.763;
/// From the left: a column through the left part of the player's picture, and where a card's
/// picture is cut.
const FACE: f64 = 21.0;
const CARD: (f64, f64) = (5.3, 487.3);
/// In shares of the width: where the league begins at the earliest. If a card is short, its picture
/// ends there.
const LEAGUE: f64 = 0.8;
/// How high cards are for their width, from the longest to the shortest ones.
const SHAPE: std::ops::Range<f64> = 0.1..0.3;
/// How wide they are at least, as a share of the screen.
const LEAST_WIDE: usize = 5;
/// The part with the names, from the card's top. Below it is the Town Hall's
/// level, which changes.
const NAMES: (f64, f64) = (10.0, 62.0);
/// How much two pictures of the same account may differ, from 0 to 1, and how
/// much more any other one has to.
const SAME: f32 = 0.2;
const CLEAR: f32 = 0.15;
/// How much of a difference between names of different sizes counts, because letters are never
/// drawn quite the same.
const RESIZED: f32 = 0.7;

/// The button that opens Supercell ID in the settings, and from there the one to switch.
const OPEN: Text<'static> = Text::at("Open", middle(299.5, 126.2), 14.75).off(40.0, 14.0);
const SWITCH: f64 = -119.0;

/// Where to tap to switch between accounts, in the game's settings.
pub fn switch(frame: &Frame, lettering: &Lettering) -> Option<(f64, f64)> {
    let scene = Scene::new(frame, lettering);
    let place = scene.place(scene.find(&OPEN)?.at).plus(SWITCH, 0.0);
    // Two white arrows on blue.
    let is_blue = |[r, g, b]: [u8; 3]| r < 110 && g > 100 && b > 200;
    (share(frame, place, 12.0, is_blue) > 0.4).then(|| place.on(frame))
}

pub struct Card {
    /// Its middle in pixels, to tap it.
    pub at: (f64, f64),
    /// What it looks like, without the league.
    pub picture: Frame,
}

/// The accounts' cards from top to bottom. Empty if the list isn't open.
pub fn read(frame: &Frame) -> Vec<Card> {
    let (w, h) = (frame.width, frame.height);
    // Other things are white, too, so what makes the most cards is right. Their corners are
    // round, and only the longest rows reach their edges.
    let mut edges: Vec<_> = (0..h).flat_map(|y| white_parts(frame, y)).collect();
    edges.sort_unstable();
    edges.dedup();
    let all = edges.into_iter().map(|at| (at, cards(frame, at)));
    let best = all.max_by_key(|((left, right), cards)| (cards.len(), right - left));
    let Some(((left, right), cards)) = best else {
        return Vec::new();
    };
    let cut = |(top, bottom): (usize, usize)| {
        let high = bottom - top;
        let at = |units: f64| left + (units * high as f64 / HIGH).round() as usize;
        let wide = (right - left) as f64;
        let (from, mut to) = (at(CARD.0), at(CARD.1));
        if to as f64 > left as f64 + (LEAGUE + 0.05) * wide {
            to = left + (LEAGUE * wide) as usize;
        }
        let rows = (top..bottom).flat_map(|y| &frame.pixels[(y * w + from) * 3..(y * w + to) * 3]);
        Card {
            at: ((left + right) as f64 / 2.0, (top + high / 2) as f64),
            picture: Frame::new(to - from, high, rows.copied().collect()),
        }
    };
    cards.into_iter().map(cut).collect()
}

fn least(frame: &Frame, x: usize, y: usize) -> u8 {
    let rgb = &frame.pixels[(y * frame.width + x) * 3..][..3];
    rgb.iter().min().copied().unwrap_or_default()
}

fn is_white(frame: &Frame, x: usize, y: usize) -> bool {
    least(frame, x, y) > 250
}

/// Around the cards it's a light gray, down to their shadows.
fn is_gray(frame: &Frame, x: usize, y: usize) -> bool {
    (215..=250).contains(&least(frame, x, y))
}

/// Where white parts of a row begin and end that are as long as a card and have gray on both
/// sides.
fn white_parts(frame: &Frame, y: usize) -> Vec<(usize, usize)> {
    let (mut out, mut start) = (Vec::new(), None);
    for x in 0..frame.width {
        if is_white(frame, x, y) {
            start = start.or(Some(x));
        } else if let Some(from) = start.take()
            && x - from >= frame.width / LEAST_WIDE
            && from > 0
            && is_gray(frame, from - 1, y)
            && is_gray(frame, x, y)
        {
            out.push((from, x));
        }
    }
    out
}

/// The tops and bottoms of the accounts' cards, if they reach from `left` to `right`.
fn cards(frame: &Frame, (left, right): (usize, usize)) -> Vec<(usize, usize)> {
    let wide = (right - left) as f64;
    let empty = left + (EMPTY * wide) as usize;
    let (mut out, mut start) = (Vec::new(), None);
    for y in 0..frame.height {
        if is_white(frame, empty, y) {
            start = start.or(Some(y));
            continue;
        }
        let Some(top) = start.take() else {
            continue;
        };
        let high = (y - top) as f64;
        let middle = usize::midpoint(top, y);
        let face = left + (FACE * high / HIGH).round() as usize;
        // The list goes on to the right edge of the screen, other windows don't. The card to
        // sign in has no player's picture.
        if SHAPE.contains(&(high / wide))
            && is_gray(frame, empty, y)
            && is_gray(frame, left - 1, middle)
            && (right..frame.width).all(|x| is_gray(frame, x, middle))
            && !is_white(frame, face, middle)
        {
            out.push((top, y));
        }
    }
    out
}

/// Where the names are on a card, in units: from the left, and from the top to the bottom. First the
/// Supercell ID's, and below it the village's, which begins somewhere in the game's icon.
const ID: (f64, f64, f64) = (81.0, 12.4, 35.2);
const VILLAGE: (f64, f64, f64) = (100.0, 38.5, 59.5);
/// The room to leave around a name. Without it letters are cut where it's shown smaller.
const ROOM: f64 = 3.0;

/// Only the village's name on a card, black on white, without the room behind it.
pub fn name(card: &Frame) -> Frame {
    let line = line(card, VILLAGE);
    let unit = card.height as f64 / HIGH;
    let (left, right) = (
        behind_icon(&line),
        last(&line) + (ROOM * unit).ceil() as usize,
    );
    let right = right.min(line.width);
    let left = first(&line, left).saturating_sub(1).min(right - 1);
    cut(&line, (left, right), (0, line.height))
}

/// A line of text as black on white. It's gray in the game, which is hard to read on other colors.
fn line(card: &Frame, (left, top, bottom): (f64, f64, f64)) -> Frame {
    let unit = card.height as f64 / HIGH;
    let [left, top, bottom] = [left, top, bottom].map(|at| (at * unit).round() as usize);
    let line = cut(card, (left.min(card.width - 1), card.width), (top, bottom));
    let behind = behind_icon(&line);
    let ink = |x, y| u32::from(255 - least(&line, x, y));
    let all = (0..line.height).flat_map(|y| (0..line.width).map(move |x| (x, y)));
    let text = all.clone().filter(|(x, _)| *x >= behind);
    let most = text.map(|(x, y)| ink(x, y)).max().unwrap_or(0).max(1);
    let black = |(x, y)| 255 - (ink(x, y) * 255 / most).min(255) as u8;
    let pixels = all.flat_map(|at| [black(at); 3]).collect();
    Frame::new(line.width, line.height, pixels)
}

fn cut(frame: &Frame, (left, right): (usize, usize), (top, bottom): (usize, usize)) -> Frame {
    let row = |y: usize| &frame.pixels[(y * frame.width + left) * 3..(y * frame.width + right) * 3];
    let pixels = (top..bottom).flat_map(row).copied().collect();
    Frame::new(right - left, bottom - top, pixels)
}

/// Whether a column has nothing on it.
fn is_empty(line: &Frame, x: usize) -> bool {
    (0..line.height).all(|y| least(line, x, y) > 215)
}

/// The first empty column, 0 if there's no icon.
fn behind_icon(line: &Frame) -> usize {
    (0..line.width).find(|x| is_empty(line, *x)).unwrap_or(0)
}

/// Where the text begins from a column on, and where it ends.
fn first(line: &Frame, from: usize) -> usize {
    (from..line.width)
        .find(|x| !is_empty(line, *x))
        .unwrap_or(from)
}

fn last(line: &Frame) -> usize {
    let last = (0..line.width).rev().find(|x| !is_empty(line, *x));
    last.map_or(1, |x| x + 1)
}

/// Only the letters of a line, up to their edges.
fn letters(card: &Frame, place: (f64, f64, f64)) -> Frame {
    let line = line(card, place);
    let left = first(&line, behind_icon(&line));
    let right = last(&line).max(left + 1);
    let has_ink = |y: &usize| (left..right).any(|x| least(&line, x, *y) < 155);
    let top = (0..line.height).find(has_ink).unwrap_or(0);
    let bottom = (0..line.height).rev().find(has_ink).unwrap_or(0);
    cut(&line, (left, right), (top, bottom + 1))
}

/// Which of the cards is the one in the picture. `None` if none is, or if it
/// isn't clear which one.
pub fn find(cards: &[Card], picture: &Frame) -> Option<usize> {
    let mut all: Vec<(f32, usize)> = cards
        .iter()
        .enumerate()
        .map(|(i, card)| (differ(&card.picture, picture), i))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (best, at) = *all.first()?;
    let clear = all.get(1).is_none_or(|(next, _)| next - best > CLEAR);
    (best < SAME && clear).then_some(at)
}

/// Whether two pictures are of the same account, also from different screens.
pub fn same(a: &Frame, b: &Frame) -> bool {
    differ(a, b) < SAME
}

/// How much two pictures differ where either has something on its card: 0 is
/// the same, 1 is nothing in common.
pub fn differ(a: &Frame, b: &Frame) -> f32 {
    if a.width.abs_diff(b.width) > 2 || a.height.abs_diff(b.height) > 2 {
        // The player's picture isn't as large on every screen, but the names are the same.
        let names = [ID, VILLAGE].map(|place| spelled(&letters(a, place), &letters(b, place)));
        return RESIZED * names.into_iter().fold(0.0, f32::max);
    }
    let unit = a.height as f64 / HIGH;
    ink_differs(a, b, (NAMES.0 * unit) as i32..(NAMES.1 * unit) as i32, 2)
}

/// The same for two names in any size.
fn spelled(a: &Frame, b: &Frame) -> f32 {
    let (small, large) = if a.height <= b.height { (a, b) } else { (b, a) };
    let long = |name: &Frame| name.width as f32 / name.height as f32;
    let longer = long(small) / long(large);
    if !(0.85..1.18).contains(&longer) {
        return 1.0;
    }
    let size = (small.width, small.height);
    let resized = shrink(large, (large.width, large.height), size);
    let resized = Frame::new(size.0, size.1, resized);
    ink_differs(small, &resized, 1..size.1 as i32 - 1, 1)
}

/// How much two pictures differ in these rows, if one is moved by up to `by` pixels.
fn ink_differs(a: &Frame, b: &Frame, rows: std::ops::Range<i32>, by: i32) -> f32 {
    let ink = |frame: &Frame, x: i32, y: i32| {
        let at = ((y * frame.width as i32 + x) * 3) as usize;
        [0, 1, 2].map(|i| 255.0 - f32::from(frame.pixels[at + i]))
    };
    let shifted = |dx: i32, dy: i32| {
        let (mut off, mut all) = (0.0, 0.0);
        for y in rows.clone() {
            for x in by..a.width.min(b.width) as i32 - by {
                let (one, other) = (ink(a, x, y), ink(b, x + dx, y + dy));
                for i in 0..3 {
                    off += (one[i] - other[i]).abs();
                    all += one[i] + other[i];
                }
            }
        }
        off / all.max(1.0)
    };
    let shifts = (-by..=by).flat_map(|dx| (-by..=by).map(move |dy| (dx, dy)));
    shifts.map(|(dx, dy)| shifted(dx, dy)).fold(1.0, f32::min)
}
