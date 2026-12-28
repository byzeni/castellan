//! Sets the defense for ranked battles, which the game wants before anyone can sign up, and
//! sometimes before any other battle, too. It costs nothing.

use std::time::{Duration, Instant};

use coc_device::Error;
use coc_vision::Word;
use coc_vision::screens::{defenses, speech};
use tracing::{info, warn};

use crate::record;
use crate::screen::Screen;
use crate::screen::view::View;

/// How long it may take altogether, and how long nothing may happen before the window is closed.
const TAKES: Duration = Duration::from_secs(60);
const SETTLES: Duration = Duration::from_secs(4);
/// The Clan Castle has 55 places at most, so this is more than enough.
const TROOPS: usize = 60;

impl Screen {
    /// Uses the village's own layout, and Dragons for the Clan Castle. Starts at the battle window,
    /// and ends there. `false` if that didn't work.
    pub async fn set_defenses(&mut self) -> Result<bool, Error> {
        info!("Setting the defense for ranked battles, the game wants one");
        let (start, mut idle) = (Instant::now(), Instant::now());
        while start.elapsed() < TAKES {
            let look = self.look().await?;
            let (frame, lettering) = (&look.frame, &self.known.lettering);
            let is_open = look.view == View::Popup;
            let arrow = defenses::arrow(frame);
            let tap = if let Some(next) = defenses::next_troop(frame, lettering) {
                self.choose_troops(next).await?;
                None
            } else if let Some(layout) = is_open
                .then(|| defenses::layout(frame, lettering))
                .flatten()
            {
                Some(layout)
            } else if (is_open && arrow.is_some()) || defenses::are_missing(frame) {
                arrow
            } else if let Some(bubble) = speech::answer(frame) {
                Some(bubble)
            } else if look.view == View::BattleMenu {
                return Ok(true);
            } else if is_open && idle.elapsed() > SETTLES {
                // The arrow is gone once there's everything.
                self.go(&look, Word::Close).await?;
                None
            } else {
                self.pause(0.3, 0.5).await;
                continue;
            };
            if let Some((x, y)) = tap {
                self.tap(x, y, 0.02, 0.01).await?;
            }
            self.pause(1.2, 1.8).await;
            idle = Instant::now();
        }
        warn!("Can't set the defense for ranked battles");
        record::keep("defenses", &self.device.frame().await?);
        Ok(false)
    }

    /// Fills the Clan Castle from the list that's open, and closes it.
    async fn choose_troops(&mut self, mut next: Option<(f64, f64)>) -> Result<(), Error> {
        for _ in 0..TROOPS {
            let Some((x, y)) = next else {
                break;
            };
            self.tap(x, y, 0.02, 0.03).await?;
            self.pause(0.4, 0.7).await;
            let frame = self.device.frame().await?;
            let Some(then) = defenses::next_troop(&frame, &self.known.lettering) else {
                return Ok(());
            };
            next = then;
        }
        self.device.back().await
    }
}
