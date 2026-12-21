//! The wake phrase while a fix's box is up: what is said next is recorded
//! until a pause and goes on its instruction, not into the app.

use super::{BEGIN, Fix, LONGEST, MORE, PAUSE};
use crate::{
    hands::{Driver, Msg},
    wake::{LOUD, rms},
};
use blitznir_core::wake::{self, CANCEL, is_command};
use std::{
    sync::{
        atomic::Ordering,
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

impl Driver {
    /// The wake phrase while a fix's box is up: what is said next goes on
    /// its instruction, not into the app. Whether one was up.
    pub(in crate::hands) fn fix_more(&mut self, feed: &mut Option<Receiver<Vec<f32>>>) -> bool {
        let (Some(app), Some((_, silence))) = (&self.fixing.app, &self.on) else {
            return false;
        };
        let loud = silence * LOUD;
        if feed.is_none() || !app(Fix::More(None)) {
            return false;
        }
        log::info!("wake: wake phrase with a fix's box up: more of its instruction");
        let feed = feed.take().expect("checked");
        self.record_more(feed, loud);
        true
    }

    /// [`Driver::fix_more`] with the wake phrase's own feed.
    pub(in crate::hands) fn fix_more_from_wake(&mut self) -> bool {
        let mut feed = self.feed.take();
        let took = self.fix_more(&mut feed);
        self.feed = feed;
        if took {
            self.heard.clear();
            // a lone edit phrase that led here starts no dictation: its
            // instruction flag must not catch the next one
            self.dictator.instruct_cancel();
            self.fixing.instructing = false;
        }
        took
    }

    /// More of the instruction, from `feed` until a pause (or [`BEGIN`] if
    /// no words come); then transcribed on this thread, which owns the
    /// model's turns, and given to the box's instruction.
    fn record_more(&mut self, feed: Receiver<Vec<f32>>, loud: f32) {
        let listening = self.fixing.listening.clone();
        listening.store(true, Ordering::Release);
        let tx = self.tx.clone();
        let hear = move || {
            let head = feed.recv_timeout(MORE).map_or(0, |b| b.len());
            let (pcm, words) = until_pause(&feed, loud, BEGIN);
            drop(feed); // the ear's tap closes
            listening.store(false, Ordering::Release);
            log::info!("wake: fix instruction: {head} + {} samples", pcm.len());
            let heard = move |d: &mut Driver| {
                let more = words.then(|| d.dictator.transcribe(&pcm, true)).flatten();
                if more.as_deref().is_some_and(|m| is_command(m, CANCEL)) {
                    return log::info!("wake: fix cancelled while its instruction was said");
                }
                let more = more.unwrap_or_default();
                let all = match &d.on {
                    Some((w, _)) => {
                        wake::strip_leftover(more.trim(), &[w.send.clone(), w.stop.clone()])
                    }
                    None => more.trim().to_string(),
                };
                if let Some(app) = &d.fixing.app {
                    app(Fix::More(Some(all)));
                }
            };
            let _ = tx.send(Msg::Run(Box::new(heard)));
        };
        if let Err(e) = thread::Builder::new()
            .name("fix-instruction".into())
            .spawn(hear)
        {
            self.fixing.listening.store(false, Ordering::Release);
            log::error!("wake: fix: {e}");
        }
    }
}

/// `feed`'s audio until a pause: [`PAUSE`] after words (a block as loud as
/// `loud`), or `wait` if none come; and whether any did.
fn until_pause(feed: &Receiver<Vec<f32>>, loud: f32, wait: Duration) -> (Vec<f32>, bool) {
    let start = Instant::now();
    let (mut pcm, mut words, mut last) = (vec![], false, start);
    while start.elapsed() < LONGEST && last.elapsed() < if words { PAUSE } else { wait } {
        match feed.recv_timeout(Duration::from_millis(200)) {
            Ok(b) => {
                if rms(&b) >= loud {
                    (words, last) = (true, Instant::now());
                }
                pcm.extend(b);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    (pcm, words)
}
