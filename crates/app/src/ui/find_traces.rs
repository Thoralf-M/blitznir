//! Find's matches in thinking traces, stepped with the answers': each trace
//! registers its text and its message's first piece in the chat, so its
//! matches sort in reading order (a trace sits above its answer).

use super::{chat_find::Match, marks::Marks};
use crate::panel::view::Msg;
use blitznir_core::markdown::{find::find, select::Piece};
use freya::prelude::*;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

/// Message index → (its first piece, its trace as shown), filled as the
/// traces render; checked against the chat's messages before use.
#[derive(Clone, Default)]
pub struct Traces(Rc<RefCell<BTreeMap<usize, (usize, String)>>>);

impl Traces {
    /// The trace of message `index`, whose text starts at piece `base`.
    pub fn register(&self, index: usize, base: usize, trace: &str) {
        self.0.borrow_mut().insert(index, (base, trace.to_string()));
    }
}

pub fn use_traces() -> Traces {
    use_provide_context(Traces::default)
}

/// One of Find's matches: in the chat's text, or in message `.0`'s trace.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Text(Match),
    Trace(usize, (usize, usize)),
}

/// Every match of `query`, in reading order: `pieces`' and those of the
/// traces in `traces` that still are `messages`' own.
pub fn hits(pieces: &[Piece], traces: &Traces, messages: &[Msg], query: &str) -> Vec<Hit> {
    let mut all: Vec<((usize, u8, usize), Hit)> = (find(pieces, query).into_iter())
        .map(|m| ((m.0.0, 1, m.0.1), Hit::Text(m)))
        .collect();
    for (&i, (base, trace)) in traces.0.borrow().iter() {
        let current = messages.get(i).is_some_and(|m| m.thinking.trim() == trace);
        if !current {
            continue; // another chat's, or a message since gone
        }
        for r in Marks::in_text(trace, query).found {
            all.push(((*base, 0, r.0), Hit::Trace(i, r)));
        }
    }
    all.sort_by_key(|(key, _)| *key);
    all.into_iter().map(|(_, h)| h).collect()
}
