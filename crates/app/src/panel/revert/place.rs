//! Where the box by the text goes, and how big it is.

use crate::ui::revert::BoxKind;
use blitznir_core::platform::Rect;

/// Its box, in points: the button, its close and a margin around them.
const PICK: (f64, f64) = (112.0, 32.0);
/// The box, in points, and its gap to the text.
pub(super) const SMALL: (f64, f64) = (400.0, 132.0);
/// Past about a sentence it widens to [`WIDE`] and grows a line at a time to
/// [`TALL`], so two versions can be read and compared without scrolling.
const SENTENCE: usize = 90;
pub(super) const WIDE: f64 = 680.0;
pub(super) const TALL: f64 = 420.0;
/// The box's own rows (head, buttons, switch, padding) and its text's line,
/// at 12 pt: about 6.6 pt a character on average.
const CHROME: f64 = 100.0;
/// The Replace/Suggest row, which only an automatic rewrite's box has.
pub(super) const SWITCH_ROW: f64 = 26.0;
const LINE: f64 = 16.0;
/// A fix box's instruction field over the one text line [`size`] counts
/// for it: without it the box's text, the edit or "Fixing…", was squeezed
/// to nothing.
const FIX_FIELD: f64 = 28.0;
/// The well the fix box's text sits in (ui/fix.rs text_well): its padding,
/// border and the gap under the model's wave; without it the text it
/// shows while the model works was squeezed out under "Fixing…".
const FIX_WELL: f64 = 24.0;
/// The preview's "Listening: say more…" line under its instruction field.
const FIX_LIVE: f64 = 20.0;
const CHAR_W: f64 = 6.6;

/// A translation box with Write out: its three buttons and its hint, about
/// 460 pt at 12 pt; in [`SMALL`] the hint was cut to "Type on or click aw…".
const WRITES_W: f64 = 480.0;

/// The box of `kind` for `text`: the small one for a sentence, else wide
/// and as tall as its lines need, up to [`TALL`] (then it scrolls).
pub fn box_size(kind: BoxKind, text: &str) -> (f64, f64) {
    let (w, h) = match kind {
        BoxKind::Pick => return PICK,
        _ => size(text),
    };
    match kind {
        BoxKind::Translation { writes: true } => (w.max(WRITES_W), h),
        _ => (w, h),
    }
}

/// A fix's box (ui/fix.rs) for its preview's text: no switch row, its
/// instruction field.
pub fn fix_box_size(text: &str) -> (f64, f64) {
    let (w, h) = size(text);
    (w, h - SWITCH_ROW + FIX_FIELD + FIX_WELL + FIX_LIVE)
}

pub(super) fn size(text: &str) -> (f64, f64) {
    if text.chars().count() <= SENTENCE && !text.contains('\n') {
        return SMALL;
    }
    let per_line = ((WIDE - 24.0) / CHAR_W).floor().max(1.0) as usize;
    let lines: usize = (text.lines())
        .map(|l| l.chars().count().div_ceil(per_line).max(1))
        .sum();
    (WIDE, (CHROME + lines as f64 * LINE).clamp(SMALL.1, TALL))
}
pub(super) const GAP: f64 = 6.0;
/// Below the menu bar: a box above a first line would sit under it.
pub(super) const TOP: f64 = 30.0;
/// Above the Dock at its default size: winit gives a screen's whole frame,
/// not the part the Dock leaves.
pub(super) const BOTTOM: f64 = 80.0;

/// Above the text where it fits, else below; without its bounds, above the
/// mouse. Never past the screen's bottom, where its buttons could not be
/// clicked: over the text's end, if a tall selection leaves no room. Kept
/// on the screen of the text or mouse (`screens`, in points: one
/// left of or above the main screen has negative coordinates).
pub(super) fn frame(
    (w, h): (f64, f64),
    text: Option<Rect>,
    mouse: Option<(f64, f64)>,
    screens: &[Rect],
) -> Option<Rect> {
    let at = text.map(|r| (r.x, r.y)).or(mouse)?;
    let all = Rect {
        w: f64::MAX,
        h: f64::MAX,
        ..Rect::default()
    };
    let s = (screens.iter().find(|s| s.contains(at)))
        .or(screens.first())
        .map_or(all, |s| *s);
    let (top, bottom) = (s.y + TOP, s.y + s.h - BOTTOM);
    let (w, h) = (w.min(s.w - 16.0), h.min(bottom - top)); // a small screen
    let (x, y) = match (text, mouse) {
        (Some(r), _) if r.y - h - GAP >= top => (r.x, r.y - h - GAP),
        (Some(r), _) => (r.x, r.y + r.h + GAP),
        (None, Some((mx, my))) => (mx - w / 2.0, (my - h - 2.0 * GAP).max(top)),
        (None, None) => return None,
    };
    let right = (s.x + s.w - w - 8.0).max(s.x + 8.0);
    Some(Rect {
        x: x.clamp(s.x + 8.0, right),
        y: y.clamp(top, (bottom - h).max(top)),
        w,
        h,
    })
}
