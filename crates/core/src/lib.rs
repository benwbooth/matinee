//! Types shared by the Matinee server and its clients (web, desktop, Hearth).
//! Everything here is plain JSON over the server's `/api`.

use serde::{Deserialize, Serialize};

mod acquire;
mod library;
mod calendar;
mod family;
mod indexers;
mod playback;
mod retention;
mod subtitles;
mod system;
pub use acquire::*;
pub use library::*;
pub use calendar::*;
pub use family::*;
pub use indexers::*;
pub use playback::*;
pub use retention::*;
pub use subtitles::*;
pub use system::*;

/// What an account may do. Ordered from most to least trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Everything, settings and accounts included. The first account is the owner.
    Owner,
    /// Watches anything and requests downloads.
    Adult,
    /// Family rules apply: sees approved titles only, requests the rest.
    Kid,
    /// Watches only; no requests.
    Guest,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Owner, Role::Adult, Role::Kid, Role::Guest];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Adult => "adult",
            Role::Kid => "kid",
            Role::Guest => "guest",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.as_str() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::Owner => "Owner",
            Role::Adult => "Adult",
            Role::Kid => "Kid",
            Role::Guest => "Guest",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Role::Owner => "Everything, including settings and accounts",
            Role::Adult => "Watches anything and can ask for downloads",
            Role::Kid => "Sees only approved titles and requests the rest",
            Role::Guest => "Watches only, no requests",
        }
    }

    /// Switching to this profile from the picker needs its PIN (or password).
    pub fn needs_pin_to_switch(self) -> bool {
        matches!(self, Role::Owner | Role::Adult)
    }
}

/// The shortest password the server accepts.
pub const MIN_PASSWORD_CHARS: usize = 8;
/// Profile PINs are this many digits.
pub const PIN_DIGITS: std::ops::RangeInclusive<usize> = 4..=6;

/// Whether `pin` is an acceptable profile PIN.
pub fn valid_pin(pin: &str) -> bool {
    PIN_DIGITS.contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `name` is an acceptable user name: lowercase letters, digits, `.`, `-`, `_`.
pub fn valid_username(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// `GET /api/setup`: whether the server still needs its first (owner) account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupState {
    pub needs_setup: bool,
}

/// `POST /api/setup`: the owner account.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupRequest {
    pub username: String,
    pub display_name: String,
    pub password: String,
}

/// `POST /api/login`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    /// Shown in the account's device list ("Firefox on Linux").
    #[serde(default)]
    pub device: String,
}

/// `GET /api/me`: the signed-in profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Me {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub role: Role,
    pub avatar: String,
    pub has_pin: bool,
    /// Private mode is on for this device: nothing watched here is recorded.
    #[serde(default)]
    pub private: bool,
    /// Subtitles by default: "off" or "on" (in `subtitle_language`).
    #[serde(default)]
    pub subtitles: String,
    /// ISO 639-2 ("eng"); empty = the server's first subtitle language.
    #[serde(default)]
    pub subtitle_language: String,
}

/// A profile in the picker (`GET /api/profiles`, signed in on this device).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: i64,
    pub display_name: String,
    pub role: Role,
    pub avatar: String,
    /// Switching to it asks for a PIN (or the password when it has none).
    pub locked: bool,
}

/// `POST /api/switch`: change this device's profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwitchRequest {
    pub id: i64,
    /// The profile's PIN, or its password when it has no PIN.
    #[serde(default)]
    pub secret: String,
}

/// An account as the owner sees it (`GET /api/users`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserRow {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub role: Role,
    pub avatar: String,
    pub has_password: bool,
    pub has_pin: bool,
    pub disabled: bool,
    pub created_at: String,
    pub last_seen: Option<String>,
}

/// `POST /api/users`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewUser {
    pub username: String,
    pub display_name: String,
    pub role: Role,
    /// Empty: the account can only be reached from the profile picker
    /// (typical for a young kid).
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub pin: String,
    #[serde(default)]
    pub avatar: String,
}

/// `PATCH /api/users/{id}`: only the fields given change. Empty `password`
/// or `pin` strings remove them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserUpdate {
    pub display_name: Option<String>,
    pub role: Option<Role>,
    pub avatar: Option<String>,
    pub password: Option<String>,
    pub pin: Option<String>,
    pub disabled: Option<bool>,
    /// "off" or "on" (`PATCH /api/me`).
    #[serde(default)]
    pub subtitles: Option<String>,
    #[serde(default)]
    pub subtitle_language: Option<String>,
}

/// `POST /api/me/password`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasswordChange {
    /// Required when the account already has a password.
    #[serde(default)]
    pub current: String,
    pub new: String,
}

/// `POST /api/me/private`: private mode on or off for this device
/// (owners and adults only).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivateMode {
    pub on: bool,
}

/// `POST /api/me/pin`: empty `pin` removes it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinChange {
    pub pin: String,
}

/// A signed-in device (`GET /api/me/sessions`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionRow {
    pub id: i64,
    pub device: String,
    pub created_at: String,
    pub last_seen: String,
    /// The session making this request.
    pub current: bool,
}

/// Avatar names; each client draws its own picture for each.
pub const AVATARS: [&str; 12] = [
    "popcorn", "ticket", "reel", "star", "rocket", "cat", "dog", "fox", "owl", "whale", "dino", "robot",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_round_trip() {
        for r in Role::ALL {
            assert_eq!(Role::parse(r.as_str()), Some(r));
        }
        assert!(Role::Owner < Role::Kid);
    }

    #[test]
    fn pins_and_names() {
        assert!(valid_pin("1234") && valid_pin("123456"));
        assert!(!valid_pin("123") && !valid_pin("12a4") && !valid_pin("1234567"));
        assert!(valid_username("ben") && valid_username("chloe.b"));
        assert!(!valid_username("Ben") && !valid_username("") && !valid_username("a b"));
    }
}
