//! When each device's bot played, and why not at other times. One line of JSON for each change.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

use coc_bot::report::Doing;
use serde::{Deserialize, Serialize};
use tracing::warn;
use utoipa::ToSchema;

use crate::api::{Bot, State};
use crate::fleet::now;

/// How long changes are kept at hand, in milliseconds. The file has all of them.
const KEPT: u64 = 60 * 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Played,
    /// In the game, but there's nothing to attack for.
    Idle,
    /// A break, or outside the playing times.
    Rested,
    /// By the user.
    Paused,
    Stopped,
    /// Something went wrong, and it tries again.
    Problem,
}

/// From when on a device's bot did something, until its next change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Period {
    /// In milliseconds since 1970.
    pub at: u64,
    pub serial: String,
    /// Who played or was idle.
    #[schema(required)]
    pub account: Option<String>,
    pub what: Activity,
    /// Why, like "all storages are full".
    #[schema(required)]
    pub why: Option<String>,
}

impl Period {
    /// `None` if it's only on its way to something else.
    fn of(serial: &str, bot: &Bot) -> Option<Self> {
        let waits = || bot.waits.get(bot.account.as_ref()?).cloned();
        let (what, why) = match bot.state {
            State::Starting | State::Looking => return None,
            State::Playing if bot.doing == Some(Doing::Resting) => (Activity::Idle, waits()),
            State::Playing => (Activity::Played, None),
            State::Resting => (Activity::Rested, None),
            State::Paused => (Activity::Paused, None),
            State::Stopped => (Activity::Stopped, bot.problem.clone()),
            State::Waiting => (Activity::Problem, bot.problem.clone()),
        };
        Some(Self {
            at: now(),
            serial: serial.into(),
            account: bot.account.clone(),
            what,
            why,
        })
    }

    fn is_same(&self, other: &Self) -> bool {
        (self.what, &self.account, &self.why) == (other.what, &other.account, &other.why)
    }
}

pub struct Times {
    /// Touched again and again, so it's known until when the server ran.
    alive: PathBuf,
    kept: Mutex<Kept>,
}

struct Kept {
    file: File,
    changes: Vec<Period>,
    /// The last one of each device.
    last: HashMap<String, Period>,
}

impl Times {
    pub fn open(folder: &Path) -> io::Result<Self> {
        let file = folder.join("times.jsonl");
        let alive = folder.join("alive");
        let mut options = OpenOptions::new();
        let mut kept = Kept {
            file: options.create(true).append(true).open(&file)?,
            changes: Vec::new(),
            last: HashMap::new(),
        };
        let first = now().saturating_sub(KEPT);
        for line in BufReader::new(File::open(&file)?).lines() {
            // The last line can be cut off after a crash.
            if let Ok(change) = serde_json::from_str::<Period>(&line?) {
                kept.last.insert(change.serial.clone(), change.clone());
                if change.at > first {
                    kept.changes.push(change);
                }
            }
        }
        // Nobody could say that it ended when the server did.
        let ended = std::fs::metadata(&alive).and_then(|file| file.modified());
        let ended = ended.ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        if let Some(ended) = ended {
            let runs = kept
                .last
                .values()
                .filter(|last| last.what != Activity::Stopped);
            let runs: Vec<Period> = runs.cloned().collect();
            for last in runs {
                kept.add(Period {
                    at: (ended.as_millis() as u64).max(last.at),
                    account: None,
                    what: Activity::Stopped,
                    why: None,
                    ..last
                })?;
            }
        }
        let times = Self {
            alive,
            kept: Mutex::new(kept),
        };
        times.beat();
        Ok(times)
    }

    /// The server still runs.
    pub fn beat(&self) {
        if let Err(e) = std::fs::write(&self.alive, []) {
            warn!("Can't note that the server runs: {e}");
        }
    }

    /// Notes what a bot does, if that changed.
    pub fn note(&self, serial: &str, bot: &Bot) {
        let Some(change) = Period::of(serial, bot) else {
            return;
        };
        let mut kept = self.lock();
        let same = |last: &Period| last.is_same(&change);
        // One that never ran has nothing to tell.
        let known = kept.last.get(serial);
        if known.is_some_and(same) || known.is_none() && change.what == Activity::Stopped {
            return;
        }
        if let Err(e) = kept.add(change) {
            warn!(serial, "Can't save when it played: {e}");
        }
    }

    /// The changes of the last weeks, the oldest first. Those from before `since` only tell what
    /// went on then.
    pub fn since(&self, since: u64) -> Vec<Period> {
        let kept = self.lock();
        let mut before = HashMap::new();
        let mut after = Vec::new();
        for change in &kept.changes {
            if change.at < since {
                before.insert(&change.serial, change);
            } else {
                after.push(change.clone());
            }
        }
        let mut all: Vec<Period> = before.into_values().cloned().collect();
        all.sort_by_key(|change| change.at);
        all.extend(after);
        all
    }

    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Kept {
    fn add(&mut self, change: Period) -> io::Result<()> {
        // It starts with the line break, so a cut off line only loses itself.
        let line = format!("\n{}", serde_json::to_string(&change)?);
        self.last.insert(change.serial.clone(), change.clone());
        self.changes.push(change);
        self.file.write_all(line.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_when_it_played_and_that_it_ended_with_the_server() {
        let folder = std::env::temp_dir().join(format!("coc-times-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let bot = |state, doing| Bot {
            state,
            doing,
            account: Some("x".into()),
            waits: [("x".to_string(), "all storages are full".to_string())].into(),
            ..Bot::default()
        };
        let times = Times::open(&folder).unwrap();
        times.note("a", &bot(State::Stopped, None));
        times.note("a", &bot(State::Starting, None));
        times.note("a", &bot(State::Playing, Some(Doing::Searching)));
        times.note("a", &bot(State::Playing, Some(Doing::Attacking)));
        times.note("a", &bot(State::Playing, Some(Doing::Resting)));
        drop(times);
        let times = Times::open(&folder).unwrap();
        let all = times.since(0);
        let what: Vec<_> = all.iter().map(|one| one.what).collect();
        assert_eq!(what, [Activity::Played, Activity::Idle, Activity::Stopped]);
        assert_eq!(all[1].why.as_deref(), Some("all storages are full"));
        // Activity went on before is still told.
        let later = times.since(now() + 1000);
        assert_eq!(later.len(), 1);
        assert_eq!(later[0].what, Activity::Stopped);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
