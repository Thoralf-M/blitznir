//! The pick following the server: one that serves a single model (Splash,
//! a llama.cpp server) and was switched to another kept the panel on the
//! old name, which the server then listed as an alias or not at all.

use super::Listing;
use crate::store::State;

/// The model to pick instead of `state`'s: its endpoint's only listed model,
/// when that is another. Several listed: none, as asking for one not loaded
/// could make the server load it.
pub fn served_instead(listings: &[Listing], state: &State) -> Option<String> {
    let listing = listings.iter().find(|l| l.endpoint == state.endpoint)?;
    match listing.models.as_deref() {
        Ok([only]) if *only != state.model => Some(only.clone()),
        _ => None,
    }
}
