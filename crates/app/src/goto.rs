//! `blitznir goto "<words>"`: `[wake] goto` without the wake word, for
//! callers that already have the words (the phone agent's relay). Same path
//! as the panel's (panel/goto.rs): a fixed press at once, else the places and
//! the model picked at the top right. Prints where it went; exit 1 when
//! nothing listed matches, so the caller can hand the words to an agent.

use blitznir_core::{
    Error, Result,
    config::{Config, Paths},
    llm::{self, CancellationToken, Client},
    places,
    store::Store,
    tasks,
};
use std::io::Write;

pub fn run(args: &[String]) -> Result<()> {
    let words = args.join(" ");
    if words.trim().is_empty() {
        return Err(Error::Config("usage: blitznir goto <words>".into()));
    }
    let platform = blitznir::platform::current();
    let place = match places::press_said(&words) {
        Some(k) => places::Place::Press(k),
        None => {
            let paths = Paths::user()?;
            let cfg = Config::load(&paths)?;
            let state = Store::new(paths, 0)?.state();
            let (ep, model) = llm::target(&cfg, &state)?;
            let list = platform.places();
            let body = tasks::goto_body(model, &list, &words);
            let rt = tokio::runtime::Runtime::new()?;
            let answer = rt.block_on(Client::new()?.stream(
                ep,
                body,
                &mut |_| {},
                &CancellationToken::default(),
            ))?;
            let pick = tasks::goto_pick(&answer, &list).and_then(|id| list.pick(id));
            pick.ok_or_else(|| Error::Llm(format!("none: {words:?} → {answer:?}")))?
        }
    };
    let to = places::label(&place);
    if !platform.go_to(&place)? {
        return Err(Error::Llm(format!(
            "{to}: refused, see Privacy → Automation"
        )));
    }
    Ok(writeln!(std::io::stdout().lock(), "{to}")?)
}
