//! One user, one session cookie. The cookie is `<expiry>.<hmac>`, so there's no
//! table of sessions and they survive restarts. Other websites can't use it,
//! because it's `SameSite=Strict`.
//!
//! Without a login the server only answers this computer (`guard`), or a proxy
//! in front of it does the login.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::http::header::COOKIE;
use axum::http::{HeaderMap, HeaderValue};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

const NAME: &str = "castellan_session";
const LASTS: u64 = 30 * 24 * 60 * 60;
/// A wrong password waits this long, and only one is checked at a time, so
/// guessing is slow.
const WRONG: Duration = Duration::from_secs(1);

/// Who gets in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Login {
    /// This computer, without a login.
    Here,
    /// Whoever knows the password.
    Password(String),
    /// Everyone, because a proxy in front does the login, like Authelia.
    Proxy,
}

pub struct Auth {
    key: [u8; 32],
    login: Login,
    one: tokio::sync::Mutex<()>,
}

impl Auth {
    pub fn new(key: [u8; 32], login: Login) -> Self {
        let one = tokio::sync::Mutex::default();
        Self { key, login, one }
    }

    /// Whether only this computer gets in.
    pub fn only_here(&self) -> bool {
        self.login == Login::Here
    }

    fn password(&self) -> Option<&str> {
        match &self.login {
            Login::Password(password) => Some(password),
            Login::Here | Login::Proxy => None,
        }
    }

    /// The cookie for a new session, if the password is right.
    pub async fn login(&self, password: &str, headers: &HeaderMap) -> Option<HeaderValue> {
        let _one = self.one.lock().await;
        if !self.password().is_some_and(|p| same(p, password)) {
            tokio::time::sleep(WRONG).await;
            return None;
        }
        let expiry = now() + LASTS;
        // Browsers drop `Secure` cookies on plain HTTP.
        let https = headers
            .get("x-forwarded-proto")
            .is_some_and(|p| p == "https");
        let secure = if https { "; Secure" } else { "" };
        let value = self.sign(expiry);
        let cookie =
            format!("{NAME}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={LASTS}{secure}");
        Some(HeaderValue::from_str(&cookie).expect("it's ASCII"))
    }

    pub fn allows(&self, headers: &HeaderMap) -> bool {
        let cookies = headers
            .get_all(COOKIE)
            .iter()
            .filter_map(|h| h.to_str().ok());
        let mut cookies = cookies.flat_map(|h| h.split(';'));
        let session = cookies.find_map(|c| c.trim().strip_prefix(NAME)?.strip_prefix('='));
        self.password().is_none() || session.is_some_and(|session| self.valid(session, now()))
    }

    fn valid(&self, session: &str, now: u64) -> bool {
        let expiry = session
            .split_once('.')
            .and_then(|(expiry, _)| expiry.parse().ok());
        expiry.is_some_and(|expiry| expiry > now && same(&self.sign(expiry), session))
    }

    /// The password is part of it, so a new one ends all sessions.
    fn sign(&self, expiry: u64) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.key).expect("any length works");
        mac.update(&expiry.to_be_bytes());
        mac.update(self.password().unwrap_or_default().as_bytes());
        let sum = mac.finalize().into_bytes();
        let hex: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("{expiry}.{hex}")
    }
}

/// Compares without telling by its time where two secrets differ.
fn same(a: &str, b: &str) -> bool {
    Sha256::digest(a) == Sha256::digest(b)
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent_back(cookie: &HeaderValue) -> HeaderMap {
        let pair = cookie.to_str().unwrap().split(';').next().unwrap();
        HeaderMap::from_iter([(COOKIE, pair.parse().unwrap())])
    }

    #[tokio::test]
    async fn the_password_gives_a_session() {
        let auth = Auth::new([7; 32], Login::Password("hunter2".into()));
        assert!(!auth.allows(&HeaderMap::new()));
        assert!(auth.login("nope", &HeaderMap::new()).await.is_none());
        let cookie = auth.login("hunter2", &HeaderMap::new()).await.unwrap();
        assert!(auth.allows(&sent_back(&cookie)));
        for other in [
            Auth::new([8; 32], Login::Password("hunter2".into())),
            Auth::new([7; 32], Login::Password("changed".into())),
        ] {
            assert!(!other.allows(&sent_back(&cookie)));
        }
    }

    #[test]
    fn old_and_changed_sessions_end() {
        let auth = Auth::new([7; 32], Login::Password("hunter2".into()));
        let session = auth.sign(2000);
        assert!(auth.valid(&session, 1000));
        assert!(!auth.valid(&session, 3000));
        assert!(!auth.valid(&session.replace("2000.", "9999."), 1000));
        assert!(!auth.valid("", 1000));
    }

    #[tokio::test]
    async fn without_a_password_theres_no_login() {
        for login in [Login::Here, Login::Proxy] {
            let auth = Auth::new([7; 32], login);
            assert!(auth.allows(&HeaderMap::new()));
            assert!(auth.login("", &HeaderMap::new()).await.is_none());
        }
    }
}
