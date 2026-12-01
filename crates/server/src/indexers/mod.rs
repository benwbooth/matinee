//! Matinee's own indexers: Cardigann definitions (Prowlarr's files) run natively.

pub mod definition;
pub mod engine;
pub mod filters;
pub mod template;

/// Sites see a current desktop browser.
pub const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
pub mod release;
