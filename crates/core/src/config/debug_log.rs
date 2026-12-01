//! `[log]`: the debug log (shared's logging.rs): what was said and every
//! hands-free decision, quoted, with the audio, for tracking down a miss.
//! Off unless Settings' Debug log switch turned it on.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Log {
    /// The debug log runs.
    pub debug: bool,
}
