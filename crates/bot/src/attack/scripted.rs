//! Attacks played by a script, see `playing`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use coc_device::Error;
use coc_game::{Building, Frame};
use coc_script::{Answer, Place, Request, Village};
use coc_vision::screens::battle;
use coc_vision::screens::cards::Kind;
use coc_vision::{Base, Loot};
use serde_json::{Map, Value, json};
use tracing::{debug, info, warn};

use crate::attack::aim::{self, Busy};
use crate::attack::bar::{Bar, Slot};
use crate::attack::battle::{BATTLE, Seen};
use crate::attack::farm::Farm;
use crate::attack::follow::{Group, Unit};
use crate::attack::on_screen;
use crate::attack::playing::Playing;
use crate::attack::sight::Sight;
use crate::known::facts::{self, AllFacts};
use crate::screen::Screen;
use crate::screen::view::View;

/// How old what a script gets to see may be.
const FRESH: Duration = Duration::from_secs(1);
/// When it was last watched so short ago, nothing has to be checked before a tap.
const KNOWN: Duration = Duration::from_secs(6);
/// How often to look closer, whether the game still runs and what covers the battle.
const CLOSER: Duration = Duration::from_secs(5);
/// A hero whose card shows no health for this long has fallen.
const GONE: Duration = Duration::from_secs(3);
/// How long a battle lasts from the first unit on.
const LENGTH: Duration = Duration::from_secs(180);
/// How old the last look may be after some were placed. Units are followed from one to the next, but
/// a look takes longer than placing a card.
const WALK_ON: Duration = Duration::from_secs(5);
/// How long a card takes to show that units landed, and that a hero or a siege machine did.
const LANDS: Duration = Duration::from_millis(400);
const FIGHTS: Duration = Duration::from_millis(1200);
/// How often to look whether the last ones landed, once the script is done.
const LAST_LOOKS: usize = 4;

/// What the script's battle looks like.
struct Fight<'a> {
    since: Instant,
    base: &'a Base,
    bar: Bar,
    /// How many of each slot are left.
    left: Vec<u32>,
    /// What was just tapped. The next look tells whether it landed.
    tapped: Vec<Tapped>,
    damage: u32,
    standing: Vec<Building>,
    heroes: Vec<Hero>,
    /// Which defenses have units in reach.
    busy: Busy,
    /// Where Air Sweepers blow, in degrees, by their corners.
    facing: HashMap<(i32, i32), u32>,
    over: bool,
    /// When it was last watched, and when more closely.
    looked: Instant,
    closer: Instant,
    /// When the script placed something first.
    first: Option<Instant>,
    /// What's left to take.
    loot: Loot,
}

/// Units or a spell that nobody has seen landing yet.
struct Tapped {
    slot: usize,
    /// How many there were before.
    before: u32,
    at: Instant,
}

/// A hero that was seen fighting, as its card showed it last.
struct Hero {
    name: String,
    /// In percent.
    health: u32,
    /// Whether it still has its ability.
    ready: bool,
    seen: Instant,
}

impl Hero {
    fn fights(&self) -> bool {
        self.seen.elapsed() < GONE
    }

    fn value(&self) -> Value {
        json!({ "name": self.name, "health": self.health, "ready": self.ready })
    }
}

impl Farm {
    /// Lets a script play until it's done or the battle is over. The bar is as
    /// the script left it. `None` if it did nothing at all.
    pub(crate) async fn scripted(
        &mut self,
        script: &str,
        base: &Base,
        bar: Bar,
    ) -> Result<(Bar, Option<Seen>), Error> {
        let calm = self.screen.frames(5).await?;
        let loot = calm.last().and_then(|frame| self.loot(frame));
        let known = &self.screen.known;
        let turned = calm.last().map_or_else(Vec::new, |frame| {
            known.sweepers.read(frame, &base.grid, &base.buildings)
        });
        self.sight = Some(Sight::new(known, base, calm, true));
        let mut fight = Fight {
            since: Instant::now(),
            base,
            left: bar.slots.iter().map(|s| s.count.unwrap_or(1)).collect(),
            bar,
            tapped: Vec::new(),
            damage: 0,
            standing: base.buildings.clone(),
            heroes: Vec::new(),
            busy: Busy::default(),
            facing: turned.iter().map(|one| (one.at, one.state)).collect(),
            over: false,
            looked: Instant::now(),
            closer: Instant::now(),
            first: None,
            loot: loot.unwrap_or_default(),
        };
        let mut playing = Playing::start(script, Village::Home);
        loop {
            match playing.next().await {
                Ok(Some(request)) => {
                    fight.over |= fight.since.elapsed() > BATTLE;
                    playing.answer(self.give(&mut fight, request).await?);
                }
                Ok(None) => break,
                Err(problem) => {
                    info!("{problem}");
                    break;
                }
            }
        }
        for _ in 0..LAST_LOOKS {
            if fight.over || fight.tapped.is_empty() {
                break;
            }
            self.watch(&mut fight).await?;
        }
        self.stop_seeing();
        let seen = Seen {
            damage: fight.damage,
            left: fight.loot,
        };
        let played = fight.over || fight.placed_any();
        Ok((fight.bar, played.then_some(seen)))
    }

    async fn give(&mut self, fight: &mut Fight<'_>, request: Request) -> Result<Answer, Error> {
        if fight.over {
            return Ok(Answer::Over);
        }
        let done = Answer::Is(Value::Null);
        match request {
            // Without this a script that only asks would never see anything new.
            Request::Buildings
            | Request::Groups
            | Request::Units
            | Request::Heroes
            | Request::Loot
            | Request::Damage
                if fight.looked.elapsed() > FRESH =>
            {
                self.watch(fight).await?;
            }
            // Nothing is tapped after the battle.
            Request::Deploy { .. } | Request::Cast { .. } | Request::Ability { .. }
                if fight.looked.elapsed() > KNOWN =>
            {
                let view = self.screen.look().await?.view;
                fight.over = is_over(view);
            }
            _ => {}
        }
        if fight.over {
            return Ok(Answer::Over);
        }
        Ok(match request {
            Request::Army => Answer::Is(fight.army()),
            Request::Buildings => {
                let facts = &self.screen.known.facts;
                let now = fight.since.elapsed();
                let standing = fight.standing.iter().map(|one| {
                    let mut value = building(one, facts);
                    value["busy"] = json!(fight.busy.seconds(one.middle(), now));
                    let turned = fight.facing.get(&(one.a, one.b));
                    value["facing"] = json!(turned.map(|turned| facts::step(f64::from(*turned))));
                    value
                });
                Answer::Is(standing.collect())
            }
            Request::Groups => {
                let sight = self.sight.iter();
                let groups = sight.flat_map(|sight| &sight.field.groups);
                Answer::Is(groups.map(group).collect())
            }
            Request::Units => {
                let sight = self.sight.iter();
                let units = sight.flat_map(|sight| &sight.field.units);
                let ours = units.filter(|unit| unit.ours);
                Answer::Is(ours.map(fighter).collect())
            }
            Request::Heroes => {
                let heroes = fight.heroes.iter().filter(|one| one.fights());
                Answer::Is(heroes.map(Hero::value).collect())
            }
            Request::Edge => {
                let edge = fight.base.edge().into_iter();
                let middle = |(a, b)| place(f64::from(a) + 0.5, f64::from(b) + 0.5);
                Answer::Is(edge.map(middle).collect())
            }
            Request::Time => Answer::Is(json!(fight.since.elapsed().as_secs_f64())),
            Request::TimeLeft => {
                let fought = fight.first.map_or(Duration::ZERO, |first| first.elapsed());
                Answer::Is(json!(LENGTH.saturating_sub(fought).as_secs()))
            }
            Request::Damage => Answer::Is(json!(fight.damage)),
            Request::Loot => Answer::Is(json!({
                "gold": fight.loot.gold,
                "elixir": fight.loot.elixir,
                "darkElixir": fight.loot.dark_elixir.unwrap_or(0),
            })),
            Request::Deploy { unit, at } => Answer::Is(json!(self.deploy(fight, &unit, at).await?)),
            Request::Cast { spell, at } => {
                let Some(slot) = fight.slot(&spell, |kind| kind == Kind::Spell) else {
                    refused(&format!("There's no {spell} left"));
                    return Ok(Answer::Is(false.into()));
                };
                // Further away it wouldn't do any more what it's for.
                let most = self.screen.known.spells.get(&spell).unwrap_or(&0.0) / 2.0;
                let can = |(x, y)| fight.base.in_reach(x, y);
                let Some((x, y)) = aim::closest((at.x, at.y), most, can) else {
                    refused(&format!(
                        "{spell} can't be cast at {:.1}, {:.1}",
                        at.x, at.y
                    ));
                    return Ok(Answer::Is(false.into()));
                };
                let cast = self.put(fight, slot, &[Place { x, y }]).await?;
                Answer::Is((cast > 0).into())
            }
            Request::Cover {
                spell,
                target,
                others,
            } => {
                let Some(radius) = self.screen.known.spells.get(&spell) else {
                    return Ok(Answer::Wrong(format!("There's no {spell}")));
                };
                let can = |(x, y)| fight.base.in_reach(x, y);
                let (x, y) = aim::cover(*radius, &target, &others, can);
                Answer::Is(place(x, y))
            }
            Request::Ability { hero } => {
                let is = |(s, left): &(&Slot, &u32)| {
                    s.kind == Kind::Hero && named(s) == hero && **left == 0
                };
                let mut placed = fight.bar.slots.iter().zip(&fight.left);
                let Some((slot, _)) = placed.find(is) else {
                    refused(&format!("{hero} isn't fighting"));
                    return Ok(Answer::Is(false.into()));
                };
                let slot = slot.clone();
                // One that was never seen fighting may only be out of view.
                let seen = fight.heroes.iter().find(|one| one.name == hero);
                let can = seen.is_none_or(|one| one.ready && one.fights());
                if !can || !fight.bar.use_ability(&mut self.screen, &slot).await? {
                    return Ok(Answer::Is(false.into()));
                }
                self.note("ability", &slot, &[]);
                // Its card takes a moment to change.
                for one in fight.heroes.iter_mut().filter(|one| one.name == hero) {
                    one.ready = false;
                }
                Answer::Is(true.into())
            }
            Request::Wait { seconds } => {
                let end = Instant::now() + Duration::from_secs_f64(seconds.clamp(0.0, 200.0));
                loop {
                    self.watch(fight).await?;
                    if fight.over {
                        return Ok(Answer::Over);
                    }
                    let rest = end.saturating_duration_since(Instant::now());
                    if rest.is_zero() {
                        break done;
                    }
                    tokio::time::sleep(rest.min(Duration::from_millis(200))).await;
                }
            }
            Request::End => {
                let look = self.screen.look().await?;
                self.end(&look).await?;
                fight.over = true;
                Answer::Over
            }
            Request::Log { text } => {
                info!("Script: {text}");
                done
            }
            Request::Problem { text, .. } => {
                warn!("The script made a mistake. {text}");
                done
            }
            Request::Village | Request::Place { .. } | Request::Tap { .. } => {
                Answer::Wrong("Only in the Builder Base".into())
            }
        })
    }

    /// Places as many of a unit as there are, and tells how many. Those that didn't land are left
    /// again after the next look.
    async fn deploy(
        &mut self,
        fight: &mut Fight<'_>,
        unit: &str,
        mut at: Vec<Place>,
    ) -> Result<u32, Error> {
        let wanted = at.len();
        at.retain(|at| fight.base.in_reach(at.x, at.y));
        if at.len() < wanted {
            let far = wanted - at.len();
            refused(&format!(
                "{far} of {wanted} places for {unit} aren't in reach"
            ));
        }
        let mut all = 0;
        // Several cards can have the same unit.
        while !at.is_empty() {
            let Some(slot) = fight.slot(unit, |kind| kind != Kind::Spell) else {
                refused(&format!("There's no {unit} left"));
                break;
            };
            let later = at.split_off(at.len().min(fight.left[slot] as usize));
            let placed = self.put(fight, slot, &at).await?;
            all += placed;
            if placed == 0 {
                break;
            }
            at = later;
        }
        if all > 0 && fight.looked.elapsed() > WALK_ON {
            self.watch(fight).await?;
        }
        Ok(all)
    }

    /// Taps places with a unit or spell. How many, which is none if its card can't be selected.
    async fn put(
        &mut self,
        fight: &mut Fight<'_>,
        slot: usize,
        at: &[Place],
    ) -> Result<u32, Error> {
        let unit = fight.bar.slots[slot].clone();
        if !fight.bar.pick(&mut self.screen, &unit).await? {
            return Ok(0);
        }
        let at: Vec<(f64, f64)> = at.iter().map(|at| (at.x, at.y)).collect();
        self.screen.taps(&on_screen(fight.base, &at)).await?;
        if unit.kind == Kind::Spell {
            self.note("spell", &unit, &at);
            let (x, y) = at[0];
            debug!("Cast {} at {x:.1}, {y:.1}", named(&unit));
        } else {
            self.placed(&unit, &at);
            debug!("Placed {} {}", at.len(), named(&unit));
        }
        // Others are waiting for the next card, so nobody waits for this one to change.
        let before = fight.left[slot];
        fight.left[slot] = before.saturating_sub(at.len() as u32);
        let now = Instant::now();
        fight.tapped.push(Tapped {
            slot,
            before,
            at: now,
        });
        if fight.first.is_none() {
            // Nothing happens before the first ones land, so nobody has to look yet.
            (fight.first, fight.looked, fight.closer) = (Some(now), now, now);
        }
        self.screen.pause(0.1, 0.2).await;
        Ok(at.len() as u32)
    }

    fn loot(&self, frame: &Frame) -> Option<Loot> {
        self.screen.loot(frame)
    }

    /// Looks what changed: the damage, where units are, and whether it's over.
    async fn watch(&mut self, fight: &mut Fight<'_>) -> Result<(), Error> {
        let frames = self.see_all(fight).await?;
        let Some(frame) = frames.last() else {
            return Ok(());
        };
        // The end shows in one picture, but only a closer look is sure.
        if is_over(self.screen.view(frame)) || fight.closer.elapsed() > CLOSER {
            fight.over = is_over(self.screen.look().await?.view);
            fight.closer = Instant::now();
        }
        fight.looked = Instant::now();
        if fight.over {
            return Ok(());
        }
        for unit in fight.missed(&self.screen, &frames) {
            refused(&format!("{unit} didn't land"));
            let placed = fight.placed_of(&unit);
            if let Some(sight) = &mut self.sight {
                sight.at_most(&unit, placed);
            }
        }
        let read = battle::damage(&self.screen.known.scene(frame));
        fight.damage = read.unwrap_or(fight.damage);
        fight.loot = self.loot(frame).unwrap_or(fight.loot);
        if let Some(sight) = &mut self.sight {
            let scene = sight.scene(&frames, fight.base);
            // Without damage nothing is gone, whatever it looks like. Some move by themselves.
            fight.standing = if fight.damage == 0 {
                fight.base.buildings.clone()
            } else {
                scene.standing.into_iter().cloned().collect()
            };
            let known = &self.screen.known;
            let flies = |name: &str| known.walks.get(name).is_some_and(|walk| walk.flies);
            let units = sight.field.units.iter().filter(|unit| unit.ours);
            let units: Vec<_> = units.map(|u| (u.place, flies(&u.name))).collect();
            let standing = fight.standing.iter().map(|b| (b.name.as_str(), b.middle()));
            let now = fight.since.elapsed();
            fight.busy.look(standing, &units, &known.facts, now);
        }
        Ok(())
    }

    /// Finds the units, and reads the heroes' cards.
    async fn see_all(&mut self, fight: &mut Fight<'_>) -> Result<Vec<Frame>, Error> {
        let frames = self.see(fight.base, &fight.bar).await?;
        if let Some(frame) = frames.last() {
            fight.see_heroes(frame);
        }
        Ok(frames)
    }
}

impl Fight<'_> {
    /// Reads the heroes' cards. One can be out of view for a moment.
    fn see_heroes(&mut self, frame: &Frame) {
        // A card that isn't used yet can look like it for a moment.
        let slots = self.bar.slots.iter().zip(&self.left);
        let placed = slots.filter(|(slot, left)| slot.kind == Kind::Hero && **left == 0);
        for (slot, _) in placed {
            let (Some(name), Some(health)) = (&slot.name, self.bar.health(frame, slot)) else {
                continue;
            };
            self.heroes.retain(|hero| hero.name != *name);
            self.heroes.push(Hero {
                name: name.clone(),
                health: (health.left * 100.0).round() as u32,
                ready: health.ready,
                seen: Instant::now(),
            });
        }
    }

    /// Looks at the cards of what was tapped, and counts what didn't land as left again. Which
    /// units that were.
    fn missed(&mut self, screen: &Screen, frames: &[Frame]) -> Vec<String> {
        let Some(frame) = frames.last() else {
            return Vec::new();
        };
        let mut missed = Vec::new();
        for tapped in std::mem::take(&mut self.tapped) {
            let unit = self.bar.slots[tapped.slot].clone();
            // Heroes and siege machines have no number, only their health tells.
            let alone = unit.count.is_none() && matches!(unit.kind, Kind::Hero | Kind::Siege);
            if tapped.at.elapsed() < if alone { FIGHTS } else { LANDS } {
                self.tapped.push(tapped);
                continue;
            }
            let left = self.bar.count_in(screen, frame, &unit);
            let left = if alone {
                // The health can be missing for a moment.
                let mut last = frames.iter().rev().take(2);
                let waits =
                    left != Some(0) && last.all(|frame| self.bar.waits(screen, frame, &unit));
                waits.then_some(tapped.before)
            } else {
                left.filter(|_| unit.count.is_some())
            };
            let Some(left) = left else { continue };
            if left > self.left[tapped.slot] {
                missed.push(named(&unit).to_owned());
            }
            self.left[tapped.slot] = left;
        }
        missed
    }

    fn placed_any(&self) -> bool {
        let mut cards = self.bar.slots.iter().zip(&self.left);
        cards.any(|(slot, left)| *left < slot.count.unwrap_or(1))
    }

    /// How many of a unit were placed, as its card tells.
    fn placed_of(&self, unit: &str) -> usize {
        let cards = self.bar.slots.iter().zip(&self.left);
        let cards = cards.filter(|(slot, _)| named(slot) == unit);
        let placed = cards.map(|(slot, left)| slot.count.unwrap_or(1).saturating_sub(*left));
        placed.sum::<u32>() as usize
    }

    fn army(&self) -> Value {
        let units = self.bar.slots.iter().zip(&self.left);
        let cards = units.map(|(slot, left)| {
            let kind = match slot.kind {
                Kind::Troop => "troop",
                Kind::Siege => "siege",
                Kind::Hero => "hero",
                Kind::Spell => "spell",
            };
            json!({ "name": named(slot), "kind": kind, "count": left })
        });
        cards.collect()
    }

    /// Which slot still has some of a unit.
    fn slot(&self, name: &str, fits: impl Fn(Kind) -> bool) -> Option<usize> {
        let mut slots = self.bar.slots.iter().zip(&self.left);
        slots.position(|(slot, left)| fits(slot.kind) && named(slot) == name && *left > 0)
    }
}

/// What scripts call it.
fn named(slot: &Slot) -> &str {
    slot.name.as_deref().unwrap_or("Unknown")
}

/// Something a script wanted that isn't possible. It goes on.
pub(crate) fn refused(why: &str) {
    info!("Script: {why}");
}

/// Explosions can hide what's on the screen, so an unknown view isn't the end.
fn is_over(view: View) -> bool {
    !matches!(view, View::Scout | View::Battle | View::Unknown)
}

pub(crate) fn place(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y })
}

pub(crate) fn fighter(unit: &Unit) -> Value {
    let (x, y) = unit.place;
    json!({ "name": unit.name, "x": x, "y": y, "sure": unit.sure })
}

pub(crate) fn group(group: &Group) -> Value {
    let (x, y) = group.place;
    let counts: Map<String, Value> = group
        .counts
        .iter()
        .map(|(name, count)| (name.clone(), json!(count)))
        .collect();
    json!({ "x": x, "y": y, "counts": counts })
}

fn building(building: &Building, facts: &AllFacts) -> Value {
    let (at, size) = (building.middle(), f64::from(building.size));
    facts::building(&building.name, at, size, facts.get(&building.name))
}
