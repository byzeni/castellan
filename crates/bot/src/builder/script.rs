//! A script that plays a village of a Builder Base battle.

use std::time::{Duration, Instant};

use coc_device::Error;
use coc_game::{BUILDER, BUILDER_HEROES, Frame};
use coc_script::{Answer, Request, Village};
use coc_vision::models::fighters::Finds;
use coc_vision::screens::builder::{self, State};
use serde::Serialize;
use serde_json::{Value, json};
use tracing::{debug, info, warn};

use crate::attack::farm::{LEAST, SIDE};
use crate::attack::follow::{Field, Follow, Group, Unit};
use crate::attack::playing::Playing;
use crate::attack::scripted::{group, place, refused};
use crate::attack::sight::spots;
use crate::builder::battle::{BATTLE, Camp, LASTS, SAME};
use crate::builder::landing::{Ground, Standing};
use crate::known::Ability;
use crate::known::facts::{self, AllFacts};
use crate::record::Recording;
use crate::report::Event;
use crate::screen::Screen;
use crate::screen::view::View;

/// How old what a script gets to see may be: cards and numbers, and the buildings, which
/// take longer to find.
const FRESH: Duration = Duration::from_millis(600);
const RECENT: Duration = Duration::from_secs(4);
/// The same for the cards while a script places one unit after the other. A look takes as long as
/// placing half a unit, and buildings aren't looked for at all then.
const HURRIED: Duration = Duration::from_secs(2);
/// How long after one unit it doesn't place others any more.
const PLACES: Duration = Duration::from_secs(3);
/// How many tiles further out a unit is tried. The red line isn't the same everywhere.
const FURTHER: [f64; 3] = [0.0, 1.5, 3.0];
/// How long a card can still show an ability that was just used.
const RESTS: Duration = Duration::from_secs(2);
/// How often units are looked for, which takes longer than a look at the cards.
const FOLLOWS: Duration = Duration::from_secs(1);
/// How long after it landed a unit surely was looked for.
const FOUND: Duration = Duration::from_secs(3);
/// How long a battle lasts from the first camp on, in each village.
const LENGTH: Duration = Duration::from_secs(120);
/// How long after its tap a card surely shows that its unit landed.
const SHOWS: Duration = Duration::from_millis(900);
/// How many looks in a row without any cards mean that it's over.
const EMPTY: usize = 8;

/// A card and what's known about it.
struct Slot {
    at: f64,
    tap: (f64, f64),
    unit: Option<String>,
    hero: bool,
    state: State,
    health: f64,
    usable: bool,
    spent: bool,
    charges: usize,
    /// How many units it has, before any of them is placed.
    count: u32,
    /// Once it's placed.
    camp: Option<Camp>,
    /// How many looks in a row it could be placed although it is.
    again: usize,
    /// Its tap, until the card shows that it landed.
    tapped: Option<Tapped>,
}

/// Where in tiles a unit was placed, and when.
#[derive(Clone, Copy)]
struct Tapped {
    on: (f64, f64),
    /// As the script wanted it, which can be closer to the base.
    wanted: (f64, f64),
    after: Duration,
}

struct Fight<'a> {
    since: Instant,
    ground: &'a Ground,
    village: u32,
    /// How many cards there were in the first village.
    own: usize,
    slots: Vec<Slot>,
    standing: Vec<Standing>,
    damage: u32,
    /// When cards and buildings were last looked at.
    looked: Instant,
    counted: Instant,
    empty: usize,
    over: bool,
    /// Where the units are. `None` if that can't be told.
    follow: Option<Follow>,
    field: Field,
    followed: Instant,
    /// How many tiles further out the last unit landed, once one did.
    out: Option<f64>,
    recording: &'a mut Option<Recording>,
}

impl Screen {
    /// Lets a script play one village: which one it is, and how many cards the first had. What it
    /// placed, which is nothing if it didn't work.
    pub(crate) async fn play_builder(
        &mut self,
        script: &str,
        ground: &Ground,
        (village, own): (u32, usize),
        recording: &mut Option<Recording>,
    ) -> Result<Vec<Camp>, Error> {
        let now = Instant::now();
        let mut fight = Fight {
            since: now,
            ground,
            village,
            own,
            slots: Vec::new(),
            standing: ground.buildings().to_vec(),
            damage: 0,
            looked: now,
            counted: now,
            empty: 0,
            over: false,
            follow: self.follow_builder(ground).await?,
            field: Field::default(),
            followed: now,
            out: None,
            recording,
        };
        self.watch_cards(&mut fight).await?;
        let mut playing = Playing::start(script, Village::Builder);
        loop {
            match playing.next().await {
                Ok(Some(request)) => {
                    fight.over |= fight.since.elapsed() > BATTLE;
                    playing.answer(self.answer(&mut fight, request).await?);
                }
                Ok(None) => break,
                Err(problem) => {
                    info!("{problem}");
                    break;
                }
            }
        }
        self.report(Event::Units(Vec::new()));
        Ok(fight.slots.into_iter().filter_map(|s| s.camp).collect())
    }

    /// Starts to follow units, before any of them landed.
    async fn follow_builder(&mut self, ground: &Ground) -> Result<Option<Follow>, Error> {
        let before = self.device.frame().await?;
        let walks = self.known.walks.clone();
        Ok(match self.known.builder_fighters() {
            Ok(fighters) => Some(Follow::new(ground.grid(), &before, fighters.kinds(), walks)),
            Err(problem) => {
                warn!("Can't tell where units are: {problem}");
                None
            }
        })
    }

    async fn answer(&mut self, fight: &mut Fight<'_>, request: Request) -> Result<Answer, Error> {
        // Placing looks by itself, and every moment counts then.
        let places = matches!(request, Request::Place { .. });
        let hurries = fight.hurries();
        let fresh = if hurries { HURRIED } else { FRESH };
        if !fight.over && !places && fight.looked.elapsed() > fresh {
            self.watch_cards(fight).await?;
        }
        if fight.over {
            return Ok(Answer::Over);
        }
        let done = Answer::Is(Value::Null);
        Ok(match request {
            Request::Army => Answer::Is(self.army(fight)),
            Request::Buildings => {
                let started = fight.slots.iter().any(|slot| slot.camp.is_some());
                if started && !hurries && fight.counted.elapsed() > RECENT {
                    let frame = self.device.frame().await?;
                    let found = self.known.find_in_builder_base(&frame, LEAST, SIDE);
                    let found = found.map_err(|e| Error::Odd(format!("no detector: {e}")))?;
                    fight.standing = fight.ground.still(&found.0, found.1);
                    fight.counted = Instant::now();
                }
                let facts = &self.known.facts;
                let standing = fight.standing.iter();
                Answer::Is(standing.map(|b| building(b, facts)).collect())
            }
            Request::Groups => Answer::Is(fight.field.groups.iter().map(group_there).collect()),
            Request::Units => {
                let ours = fight.field.units.iter().filter(|unit| unit.ours);
                Answer::Is(ours.map(unit_there).collect())
            }
            Request::Edge => {
                let edge = fight.ground.edge().into_iter();
                Answer::Is(edge.map(|(x, y)| place(x, y)).collect())
            }
            Request::Village => Answer::Is(json!(fight.village.clamp(1, 2))),
            Request::Time => Answer::Is(json!(fight.since.elapsed().as_secs_f64())),
            Request::TimeLeft => {
                let placed = fight.slots.iter().filter_map(|slot| slot.camp);
                let first = placed.map(|camp| camp.placed).min();
                let fought = first.map_or(Duration::ZERO, |first| first.elapsed());
                Answer::Is(json!(LENGTH.saturating_sub(fought).as_secs()))
            }
            Request::Damage => Answer::Is(json!(fight.damage)),
            Request::Place { card, at } => {
                let at = (at.x, at.y);
                let refuses = fight.refuses(card, at);
                let landed = refuses.is_none() && self.land(fight, card, at).await?;
                if !landed {
                    let name = fight.slots.get(card).map_or("It", Slot::name);
                    refused(&refuses.unwrap_or_else(|| format!("{name} can't land there")));
                }
                Answer::Is(landed.into())
            }
            Request::Tap { card } => match fight.slots.get_mut(card) {
                // It can fall, or use it by itself, between the script's look and this.
                None => Answer::Is(false.into()),
                Some(slot) if slot.state != State::Fighting || !slot.usable => {
                    Answer::Is(false.into())
                }
                Some(slot) => {
                    self.tap(slot.tap.0, slot.tap.1, 0.06, 0.06).await?;
                    if let Some(recording) = &mut fight.recording {
                        recording.note("ability", json!({ "card": slot.at }));
                    }
                    (slot.usable, slot.charges) = (false, 0);
                    if let Some(camp) = &mut slot.camp {
                        camp.used = Some(Instant::now());
                    }
                    Answer::Is(true.into())
                }
            },
            Request::Wait { seconds } => {
                let end = Instant::now() + Duration::from_secs_f64(seconds.clamp(0.0, 200.0));
                loop {
                    let rest = end.saturating_duration_since(Instant::now());
                    if rest.is_zero() {
                        break done;
                    }
                    tokio::time::sleep(rest.min(Duration::from_millis(300))).await;
                    self.watch_cards(fight).await?;
                    if fight.over {
                        return Ok(Answer::Over);
                    }
                }
            }
            Request::Log { text } => {
                info!("Script: {text}");
                done
            }
            Request::Problem { text, .. } => {
                warn!("The script made a mistake. {text}");
                done
            }
            _ => Answer::Wrong("Only in the home village".into()),
        })
    }

    /// Places a card, a bit further out if it can't land there. `false` if that doesn't work
    /// either. Once it's known how far out units land, the next ones aren't waited for, like a
    /// person does it: `watch_cards` sees who didn't land.
    async fn land(
        &mut self,
        fight: &mut Fight<'_>,
        card: usize,
        at: (f64, f64),
    ) -> Result<bool, Error> {
        if let (Some(tiles), 1) = (fight.out, fight.slots[card].count) {
            let on = fight.ground.further(at, tiles);
            if fight.ground.is_reachable(on) {
                self.tap_down(fight, card, (at, on)).await?;
                return Ok(true);
            }
        }
        self.land_surely(fight, card, at).await
    }

    /// Selects a card and taps where its unit should land.
    async fn tap_down(
        &mut self,
        fight: &mut Fight<'_>,
        card: usize,
        (wanted, on): ((f64, f64), (f64, f64)),
    ) -> Result<(), Error> {
        let (x, y) = fight.slots[card].tap;
        self.tap(x, y, 0.06, 0.06).await?;
        self.pause(0.1, 0.22).await;
        let (x, y) = fight.ground.on_screen(on);
        self.tap(x, y, 0.012, 0.012).await?;
        let slot = &mut fight.slots[card];
        if let Some(recording) = &mut fight.recording {
            let place = json!({ "card": slot.at, "at": [x, y], "units": slot.count });
            recording.note("place", place);
        }
        slot.state = State::Fighting;
        slot.camp = Some(Camp {
            at: slot.at,
            placed: Instant::now(),
            used: None,
        });
        slot.tapped = Some(Tapped {
            on,
            wanted,
            after: fight.since.elapsed(),
        });
        self.pause(0.05, 0.12).await;
        Ok(())
    }

    /// The same as `land`, and waits until the card shows it.
    async fn land_surely(
        &mut self,
        fight: &mut Fight<'_>,
        card: usize,
        at: (f64, f64),
    ) -> Result<bool, Error> {
        for tiles in outwards(fight.out.unwrap_or(0.0)) {
            let on = fight.ground.further(at, tiles);
            if !fight.ground.is_reachable(on) {
                continue;
            }
            self.tap_down(fight, card, (at, on)).await?;
            let Slot {
                at: middle, count, ..
            } = fight.slots[card];
            for _ in 0..5 {
                // Once one of them landed, the others can, too.
                if count > 1 && self.left_on(middle).await? < count {
                    let place = fight.ground.on_screen(on);
                    self.place_rest(middle, place).await?;
                }
                if self.has_landed(middle).await? {
                    fight.out = Some(tiles);
                    fight.landed(card);
                    return Ok(true);
                }
                self.pause(0.05, 0.1).await;
            }
            fight.slots[card].take_back();
        }
        Ok(false)
    }

    /// Whether nothing on a card can be placed any more.
    async fn has_landed(&mut self, card: f64) -> Result<bool, Error> {
        let cards = builder::cards(&self.device.frame().await?);
        let near = SAME * self.height();
        let own = cards.iter().find(|one| (one.at.0 - card).abs() < near);
        Ok(own.is_some_and(|one| one.state != State::Ready))
    }

    /// Looks what the cards and the damage say, and whether it's over.
    async fn watch_cards(&mut self, fight: &mut Fight<'_>) -> Result<(), Error> {
        let goes_on = |view| matches!(view, View::Battle | View::Scout | View::Unknown);
        let mut frame = self.device.frame().await?;
        // Its cards say that it goes on. Reading the whole screen takes much longer. The end shows
        // in one picture, but only a closer look is sure.
        if builder::cards(&frame).is_empty() && !goes_on(self.view(&frame)) {
            let look = self.look().await?;
            if !goes_on(look.view) {
                fight.over = true;
                return Ok(());
            }
            frame = look.frame;
        }
        fight.looked = Instant::now();
        let near = SAME * self.height();
        let cards = builder::cards(&frame);
        fight.empty = if cards.is_empty() { fight.empty + 1 } else { 0 };
        fight.over |= fight.empty > EMPTY;
        // All of them are there from the start.
        let start = fight.slots.is_empty();
        let (mut landed, mut missed) = (Vec::new(), Vec::new());
        for card in cards {
            if start {
                fight.slots.push(Slot {
                    at: card.at.0,
                    tap: card.at,
                    unit: None,
                    hero: card.hero,
                    state: card.state,
                    health: card.health,
                    usable: card.usable,
                    spent: card.spent,
                    charges: card.charges,
                    count: builder::left_on(&frame, &self.known.lettering, card.at.0),
                    camp: None,
                    again: 0,
                    tapped: None,
                });
            }
            let same = |slot: &Slot| (slot.at - card.at.0).abs() < near;
            let Some(i) = fight.slots.iter().position(same) else {
                continue;
            };
            let slot = &mut fight.slots[i];
            if let Some(tapped) = slot.tapped {
                if card.state != State::Ready {
                    landed.push(i);
                } else {
                    let since = slot.camp.map(|camp| camp.placed.elapsed());
                    if since > Some(SHOWS) {
                        missed.push((i, tapped.wanted));
                    }
                    continue;
                }
            }
            if slot.camp.is_some() && card.state == State::Ready {
                // The next village, or only a moment.
                slot.again += 1;
                fight.over |= slot.again >= LASTS;
                continue;
            }
            slot.again = 0;
            let used = slot.camp.and_then(|camp| camp.used);
            let resting = used.is_some_and(|used| used.elapsed() < RESTS);
            (slot.state, slot.health) = (card.state, card.health);
            slot.usable = card.usable && !resting;
            slot.spent = card.spent;
            slot.charges = if resting { 0 } else { card.charges };
            if slot.unit.is_none() && !slot.hero {
                let name = self.known.units.builder_name(&frame, slot.at);
                slot.unit = name.map(String::from);
            }
        }
        for card in landed {
            fight.landed(card);
        }
        // The first card is the hero's, but can't be told any more once it's gone.
        if let Some(first) = fight.slots.first_mut().filter(|_| start) {
            first.hero |= first.state == State::Gone && first.unit.is_none();
        }
        let damage = builder::damage(&frame, &self.known.lettering);
        fight.damage = damage.unwrap_or(0).max(fight.damage);
        let left = fight.slots.iter().any(|slot| slot.state != State::Gone);
        // Cards with several troops are gray as soon as those are placed, and they fight on. It
        // takes a moment until they're found.
        let fights = fight.field.units.iter().any(|unit| unit.ours);
        let placed = fight.slots.iter().filter_map(|slot| slot.camp);
        let calm = placed.map(|camp| camp.placed.elapsed()).min() > Some(FOUND);
        fight.over |= !left && !fights && calm;
        self.find_units(fight, &frame);
        for (card, wanted) in missed {
            debug!("{} didn't land, trying again", fight.slots[card].name());
            fight.slots[card].take_back();
            self.land_surely(fight, card, wanted).await?;
        }
        Ok(())
    }

    /// Remembers a picture, and once in a while finds the units in it.
    fn find_units(&mut self, fight: &mut Fight<'_>, frame: &Frame) {
        let Some(follow) = &mut fight.follow else {
            return;
        };
        let now = fight.since.elapsed();
        let landed = fight.slots.iter().any(|slot| slot.camp.is_some());
        if fight.over || !landed || fight.followed.elapsed() < FOLLOWS {
            follow.glance(frame, now);
            return;
        }
        for (card, slot) in fight.slots.iter().enumerate() {
            if slot.camp.is_some() {
                follow.card(card, slot.state != State::Gone);
            }
        }
        let fighters = self.known.builder_fighters();
        match fighters.and_then(|fighters| follow.look(fighters, frame, now)) {
            Ok(field) => {
                let size = (frame.width, frame.height);
                let shown = spots(&field.units, &fight.ground.grid(), size);
                fight.field = field;
                self.report(Event::Units(shown));
            }
            Err(problem) => {
                warn!("Can't find units: {problem}");
                fight.follow = None;
            }
        }
        fight.followed = Instant::now();
    }

    fn army(&self, fight: &Fight<'_>) -> Value {
        let camps = fight.slots.iter().enumerate().map(|(card, slot)| {
            let ability = slot.unit.as_ref();
            let ability = ability.and_then(|unit| self.known.abilities.get(unit));
            json!(Shown {
                card,
                unit: slot.name(),
                hero: slot.hero,
                state: match slot.state {
                    State::Ready => "ready",
                    State::Fighting => "fighting",
                    State::Gone => "gone",
                },
                health: (slot.health * 100.0).round(),
                fresh: fight.village > 1 && card >= fight.own,
                usable: slot.usable,
                spent: slot.spent && ability == Some(&Ability::Once),
                charges: slot.charges,
                ability: ability.map(|ability| named(*ability)),
            })
        });
        camps.collect()
    }
}

/// How many tiles further out a unit is tried, first as far as the last one landed. Where the red
/// line is further away for one it mostly is for all, and every try in vain takes two seconds.
pub(crate) fn outwards(last: f64) -> impl Iterator<Item = f64> {
    let further = FURTHER.into_iter().filter(move |tiles| *tiles >= last);
    further.chain(FURTHER.into_iter().filter(move |tiles| *tiles < last))
}

impl Fight<'_> {
    /// Whether the script is placing one unit after the other, and some are left.
    fn hurries(&self) -> bool {
        let placed = self.slots.iter().filter_map(|slot| slot.camp);
        let last = placed.map(|camp| camp.placed.elapsed()).min();
        last.is_some_and(|last| last < PLACES)
            && self.slots.iter().any(|slot| slot.state == State::Ready)
    }

    /// A card showed that its unit landed.
    fn landed(&mut self, card: usize) {
        let slot = &mut self.slots[card];
        let Some(tapped) = slot.tapped.take() else {
            return;
        };
        // One with several is gray then.
        slot.state = if slot.count > 1 {
            State::Gone
        } else {
            State::Fighting
        };
        let names = match &slot.unit {
            Some(unit) => vec![unit.as_str()],
            None if slot.hero => BUILDER_HEROES.to_vec(),
            None => Vec::new(),
        };
        if let Some(follow) = &mut self.follow {
            follow.placed_card(card, &names, slot.count, tapped.on, tapped.after);
        }
    }

    /// Why a card can't be placed somewhere, if so.
    fn refuses(&self, card: usize, at: (f64, f64)) -> Option<String> {
        let Some(slot) = self.slots.get(card) else {
            return Some(format!("There's no card {card}"));
        };
        if slot.state != State::Ready {
            return Some(format!("{} is already placed", slot.name()));
        }
        let far = !self.ground.is_reachable(at);
        far.then(|| format!("{:.1}, {:.1} isn't in reach", at.0, at.1))
    }
}

impl Slot {
    /// It didn't land after all.
    fn take_back(&mut self) {
        (self.state, self.camp, self.tapped) = (State::Ready, None, None);
    }

    /// What scripts call it.
    fn name(&self) -> &str {
        match &self.unit {
            Some(unit) => unit.trim_start_matches(BUILDER),
            None if self.hero => "Hero",
            None => "Unknown",
        }
    }
}

/// A card as scripts get to see it, `Camp` in `builder.d.ts`.
#[derive(Serialize)]
pub(crate) struct Shown<'a> {
    pub card: usize,
    pub unit: &'a str,
    pub hero: bool,
    pub state: &'static str,
    /// In percent.
    pub health: f64,
    pub fresh: bool,
    pub usable: bool,
    pub spent: bool,
    pub charges: usize,
    pub ability: Option<&'static str>,
}

/// What scripts call it.
pub(crate) fn named(ability: Ability) -> &'static str {
    match ability {
        Ability::Once => "once",
        Ability::Again => "again",
        Ability::Switch => "switch",
    }
}

/// What scripts get to know about a unit.
pub(crate) fn unit_there(unit: &Unit) -> Value {
    let (x, y) = unit.place;
    let name = unit.name.trim_start_matches(BUILDER);
    json!({ "name": name, "x": x, "y": y, "sure": unit.sure, "card": unit.card })
}

/// The same for some of them, whose names are without what says that they're from here.
pub(crate) fn group_there(one: &Group) -> Value {
    let counts = one.counts.iter();
    let named = counts.map(|(name, n)| (name.trim_start_matches(BUILDER).to_string(), *n));
    group(&Group {
        place: one.place,
        counts: named.collect(),
    })
}

pub(crate) fn building(building: &Standing, facts: &AllFacts) -> Value {
    let known = facts.get(&format!("{BUILDER}{}", building.name));
    facts::building(&building.name, building.at, building.size, known)
}
