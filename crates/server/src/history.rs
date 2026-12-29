//! All attacks, one line of JSON each.

use std::collections::{BTreeMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use chrono::{Local, TimeZone};
use coc_bot::config::limits::Today;
use coc_bot::report::{How, Village};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::fleet::now;
use crate::store::open_id;

/// How many attacks are kept at hand. The file has all of them.
const RECENT: usize = 1000;
/// How many days are told, and how long one is in milliseconds.
const DAYS: u64 = 30;
const DAY: u64 = 24 * 60 * 60 * 1000;
const HOUR: u64 = 60 * 60 * 1000;
/// Longer breaks between two attacks don't count as playing.
const BREAK: u64 = 10 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Attack {
    /// When it was over, in milliseconds since 1970.
    pub at: u64,
    pub serial: String,
    /// By its id. Only missing in older files.
    #[schema(required)]
    pub account: Option<String>,
    pub village: Village,
    /// `None` in the Builder Base, which doesn't tell.
    #[schema(required)]
    pub offered: Option<Loot>,
    pub gained: Loot,
    /// In percent, up to 200 in the Builder Base.
    pub damage: u32,
    pub seconds: u32,
    /// What it was played with. Not known of older ones.
    #[serde(default)]
    pub how: How,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Loot {
    pub gold: u32,
    pub elixir: u32,
    /// `None` if there's no such thing.
    #[schema(required)]
    pub dark_elixir: Option<u32>,
}

impl Loot {
    fn fits_in(&self, offered: &Self) -> bool {
        self.gold <= offered.gold
            && self.elixir <= offered.elixir
            && self.dark_elixir.unwrap_or(0) <= offered.dark_elixir.unwrap_or(0)
    }
}

impl From<coc_vision::Loot> for Loot {
    fn from(loot: coc_vision::Loot) -> Self {
        Self {
            gold: loot.gold,
            elixir: loot.elixir,
            dark_elixir: loot.dark_elixir,
        }
    }
}

impl From<coc_vision::Stored> for Loot {
    fn from(stored: coc_vision::Stored) -> Self {
        Self {
            gold: stored.gold,
            elixir: stored.elixir,
            dark_elixir: stored.dark_elixir,
        }
    }
}

/// What a village did on one day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct Day {
    /// Like `2026-12-24`, by the server's clock.
    pub date: String,
    pub serial: String,
    #[schema(required)]
    pub account: Option<String>,
    /// At home, and what they brought.
    pub attacks: u32,
    pub gained: Loot,
    /// In the Builder Base.
    pub battles: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct Total {
    pub gold: u64,
    pub elixir: u64,
    pub dark_elixir: u64,
}

impl Total {
    fn add(&mut self, loot: Loot) {
        self.merge(&Self {
            gold: loot.gold.into(),
            elixir: loot.elixir.into(),
            dark_elixir: loot.dark_elixir.unwrap_or(0).into(),
        });
    }

    fn merge(&mut self, other: &Self) {
        self.gold += other.gold;
        self.elixir += other.elixir;
        self.dark_elixir += other.dark_elixir;
    }
}

/// What an account's attacks in one village brought within an hour or a day.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct Gains {
    /// When it begins, in milliseconds since 1970.
    pub at: u64,
    #[schema(required)]
    pub account: Option<String>,
    pub village: Village,
    pub attacks: u32,
    pub gained: Total,
    /// What there was to take, and what of it was taken, only of attacks where both are known.
    pub offered: Total,
    pub taken: Total,
    /// Added up, in percent.
    pub damage: u64,
    /// How long they took.
    pub seconds: u64,
    /// The time from one attack to the next without longer breaks, and what those brought, gold
    /// and elixir together.
    pub played: u64,
    pub played_loot: u64,
}

impl Gains {
    fn merge(&mut self, other: &Self) {
        self.attacks += other.attacks;
        self.gained.merge(&other.gained);
        self.offered.merge(&other.offered);
        self.taken.merge(&other.taken);
        self.damage += other.damage;
        self.seconds += other.seconds;
        self.played += other.played;
        self.played_loot += other.played_loot;
    }
}

/// An hour, and whose attacks in which village.
type Key = (u64, Option<String>, bool);

pub struct History {
    kept: Mutex<Kept>,
}

struct Kept {
    file: File,
    recent: VecDeque<Attack>,
    /// The newest at the end.
    days: Vec<Day>,
    hours: BTreeMap<Key, Gains>,
    /// When the last attack of each account in each village was over.
    last: BTreeMap<(Option<String>, bool), u64>,
}

impl History {
    pub fn open(file: &Path) -> io::Result<Self> {
        let mut options = OpenOptions::new();
        let mut kept = Kept {
            file: options.create(true).append(true).open(file)?,
            recent: VecDeque::new(),
            days: Vec::new(),
            hours: BTreeMap::new(),
            last: BTreeMap::new(),
        };
        for line in BufReader::new(File::open(file)?).lines() {
            // The last line can be cut off after a crash.
            if let Ok(attack) = serde_json::from_str::<Attack>(&line?) {
                // Before 0.3 the village that's open had no account.
                let account = attack.account.or_else(|| Some(open_id(&attack.serial)));
                kept.push(Attack { account, ..attack });
            }
        }
        Ok(Self {
            kept: Mutex::new(kept),
        })
    }

    pub fn add(&self, attack: Attack) -> io::Result<()> {
        // It starts with the line break, so a cut off line only loses itself.
        let line = format!("\n{}", serde_json::to_string(&attack)?);
        let mut kept = self.lock();
        kept.push(attack);
        kept.file.write_all(line.as_bytes())
    }

    /// What a village did at home since midnight, on any device.
    pub fn today(&self, account: &str) -> Today {
        let today = date(now());
        let kept = self.lock();
        let days = kept.days.iter().rev().take_while(|day| day.date == today);
        let own = days.filter(|day| day.account.as_deref() == Some(account));
        own.fold(Today::default(), |sum, day| Today {
            attacks: sum.attacks + day.attacks,
            gained: sum
                .gained
                .saturating_add(day.gained.gold)
                .saturating_add(day.gained.elixir),
        })
    }

    /// The last ones, the newest first.
    pub fn recent(&self) -> Vec<Attack> {
        self.lock().recent.iter().rev().cloned().collect()
    }

    /// Every village on each of the last days, the oldest first.
    pub fn days(&self) -> Vec<Day> {
        let first = date(now().saturating_sub(DAYS * DAY));
        let kept = self.lock();
        let days = kept.days.iter().filter(|day| day.date > first);
        days.cloned().collect()
    }

    /// All attacks from some time on by the hour or by the day, the oldest first.
    pub fn gains(&self, since: u64, by_day: bool) -> Vec<Gains> {
        let kept = self.lock();
        let hours = kept.hours.range((since, None, false)..);
        if !by_day {
            return hours.map(|(_, part)| part.clone()).collect();
        }
        let mut days: BTreeMap<Key, Gains> = BTreeMap::new();
        for ((at, account, builder), part) in hours {
            let at = midnight(*at);
            let day = days.entry((at, account.clone(), *builder));
            day.or_insert_with(|| Gains {
                at,
                account: account.clone(),
                village: part.village,
                ..Gains::default()
            })
            .merge(part);
        }
        days.into_values().collect()
    }

    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Kept {
    fn push(&mut self, attack: Attack) {
        self.count(&attack);
        self.count_hour(&attack);
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back(attack);
    }

    fn count_hour(&mut self, attack: &Attack) {
        let builder = attack.village == Village::Builder;
        let at = attack.at / HOUR * HOUR;
        let last = self
            .last
            .insert((attack.account.clone(), builder), attack.at);
        let key = (at, attack.account.clone(), builder);
        let part = self.hours.entry(key).or_insert_with(|| Gains {
            at,
            account: attack.account.clone(),
            village: attack.village,
            ..Gains::default()
        });
        part.attacks += 1;
        part.gained.add(attack.gained);
        // One where a digit was misread would say that more was taken than there was.
        if let Some(offered) = attack.offered
            && attack.gained.fits_in(&offered)
        {
            part.offered.add(offered);
            part.taken.add(attack.gained);
        }
        part.damage += u64::from(attack.damage);
        part.seconds += u64::from(attack.seconds);
        // What an attack brought belongs to the time since the one before.
        let since = last.map(|last| attack.at.saturating_sub(last));
        if let Some(since) = since.filter(|since| *since < BREAK) {
            part.played += since;
            part.played_loot += u64::from(attack.gained.gold) + u64::from(attack.gained.elixir);
        }
    }

    fn count(&mut self, attack: &Attack) {
        let date = date(attack.at);
        let is = |day: &Day| day.is(&date, &attack.serial, attack.account.as_deref());
        let at = self.days.iter().rposition(is).unwrap_or_else(|| {
            self.days.push(Day {
                date: date.clone(),
                serial: attack.serial.clone(),
                account: attack.account.clone(),
                attacks: 0,
                gained: Loot::default(),
                battles: 0,
            });
            self.days.len() - 1
        });
        let day = &mut self.days[at];
        // The Builder Base has gold of its own.
        if attack.village == Village::Builder {
            day.battles += 1;
            return;
        }
        day.attacks += 1;
        let (all, new) = (&mut day.gained, attack.gained);
        all.gold = all.gold.saturating_add(new.gold);
        all.elixir = all.elixir.saturating_add(new.elixir);
        if let Some(dark) = new.dark_elixir {
            all.dark_elixir = Some(all.dark_elixir.unwrap_or(0).saturating_add(dark));
        }
    }
}

impl Day {
    fn is(&self, date: &str, serial: &str, account: Option<&str>) -> bool {
        self.date == date && self.serial == serial && self.account.as_deref() == account
    }
}

/// The day of a time in milliseconds since 1970.
fn date(at: u64) -> String {
    let time = Local.timestamp_millis_opt(at as i64).earliest();
    time.map_or_else(String::new, |time| time.format("%F").to_string())
}

/// When the day of a time began, both in milliseconds since 1970.
fn midnight(at: u64) -> u64 {
    let day = Local.timestamp_millis_opt(at as i64).earliest();
    let start = day.and_then(|time| {
        let start = time.date_naive().and_hms_opt(0, 0, 0)?;
        Local.from_local_datetime(&start).earliest()
    });
    start.map_or(at, |start| start.timestamp_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_restart_and_a_cut_off_line() {
        let name = format!("coc-history-{}.jsonl", std::process::id());
        let file = std::env::temp_dir().join(name);
        let attack = |at| Attack {
            at,
            serial: "a".into(),
            account: Some("x".into()),
            village: Village::Home,
            offered: None,
            gained: Loot::default(),
            damage: 50,
            seconds: 60,
            how: How::default(),
        };
        let history = History::open(&file).unwrap();
        history.add(attack(1)).unwrap();
        history.add(attack(2)).unwrap();
        drop(history);
        let mut broken = OpenOptions::new().append(true).open(&file).unwrap();
        broken.write_all(b"\n{\"at\": 3, \"ser").unwrap();
        let history = History::open(&file).unwrap();
        history.add(attack(4)).unwrap();
        drop(history);
        let recent = History::open(&file).unwrap().recent();
        assert_eq!(recent, [attack(4), attack(2), attack(1)]);
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn sums_up_days() {
        let name = format!("coc-days-{}.jsonl", std::process::id());
        let file = std::env::temp_dir().join(name);
        let history = History::open(&file).unwrap();
        let attack = |at, account: Option<&str>, village| Attack {
            at,
            serial: "a".into(),
            account: account.map(String::from),
            village,
            offered: None,
            gained: Loot {
                gold: 10,
                elixir: 5,
                dark_elixir: None,
            },
            damage: 50,
            seconds: 60,
            how: How::default(),
        };
        let at = now();
        for (at, account, village) in [
            (at - 40 * DAY, None, Village::Home),
            (at - 2 * DAY, None, Village::Home),
            (at, Some("x"), Village::Home),
            (at, None, Village::Home),
            (at, None, Village::Builder),
            (at, None, Village::Home),
        ] {
            history.add(attack(at, account, village)).unwrap();
        }
        assert_eq!(history.today("x").attacks, 1);
        assert_eq!(history.today("y").attacks, 0);
        // The same account played on another device, too.
        let there = Attack {
            serial: "b".into(),
            ..attack(at, Some("x"), Village::Home)
        };
        history.add(there).unwrap();
        let today = history.today("x");
        assert_eq!((today.attacks, today.gained), (2, 30));
        // Older versions didn't say whose the open village was.
        let history = History::open(&file).unwrap();
        assert_eq!(history.today(&open_id("a")).attacks, 2);
        let days = history.days();
        let short: Vec<_> = days.iter().map(|day| (day.attacks, day.battles)).collect();
        assert_eq!(short, [(1, 0), (1, 0), (2, 1), (1, 0)]);
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn hours_and_days_add_up() {
        let file = std::env::temp_dir().join(format!("coc-gains-{}.jsonl", std::process::id()));
        let history = History::open(&file).unwrap();
        let loot = |gold| Loot {
            gold,
            elixir: 0,
            dark_elixir: Some(1),
        };
        let start = midnight(now()) - DAY + 5 * HOUR;
        // The third comes after a break, and the last one's loot was misread.
        for (minutes, offered, gained) in [(0, 200, 100), (5, 200, 50), (55, 100, 100), (61, 5, 70)]
        {
            let attack = Attack {
                at: start + minutes * 60 * 1000,
                serial: "a".into(),
                account: Some("x".into()),
                village: Village::Home,
                offered: Some(loot(offered)),
                gained: loot(gained),
                damage: 50,
                seconds: 60,
                how: How::default(),
            };
            history.add(attack).unwrap();
        }
        let hours = history.gains(0, false);
        assert_eq!(hours.len(), 2);
        let (first, second) = (&hours[0], &hours[1]);
        assert_eq!((first.at, first.attacks), (start, 3));
        assert_eq!((first.offered.gold, first.taken.gold), (500, 250));
        assert_eq!((first.played, first.played_loot), (5 * 60 * 1000, 50));
        assert_eq!((second.gained.gold, second.offered.gold), (70, 0));
        assert_eq!((second.played, second.played_loot), (6 * 60 * 1000, 70));
        let days = history.gains(0, true);
        assert_eq!(days.len(), 1);
        assert_eq!((days[0].at, days[0].attacks), (midnight(start), 4));
        assert_eq!((days[0].gained.gold, days[0].damage), (320, 200));
        assert!(history.gains(now(), false).is_empty());
        std::fs::remove_file(file).unwrap();
    }
}
