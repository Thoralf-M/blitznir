//! The menu-bar item on Freya's tray (tray-icon + muda): the state as its
//! title on macOS, as its icon on Linux, and the menu.
//!
//! tray-icon is !Send and lives on one thread: the main thread on macOS,
//! Freya's own GTK thread on Linux (freya-winit lib.rs:189), and Freya hands
//! out no handle to it. So the icon sits in a thread-local there, and every
//! change is posted to that thread: `LaunchProxy::post_callback` on macOS,
//! `glib::idle_add_once` on Linux.

mod icons;
mod working;

use crate::{autostart, panel::Panel};
use blitznir::{
    platform,
    session::{Dictator, FLASH, title},
};
use blitznir_core::{dictation::Phase, lock, platform::Platform};
use freya::{
    prelude::{LaunchProxy, RendererContext},
    tray::{
        Icon, TrayEvent, TrayIcon, TrayIconBuilder,
        menu::{self, CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    },
};
use icons::{glow_frames, state_icon};
use std::{
    cell::RefCell,
    sync::{Arc, Mutex, OnceLock, Weak, mpsc},
    thread,
    time::{Duration, Instant},
};

/// Lightning (zap.rs) makes the hammer glow up to this strength and back.
pub const GLOW_PEAK: usize = 5;
/// A question to the tray's thread gives up after this.
const ASK_WAIT: Duration = Duration::from_millis(200);

thread_local! {
    /// Set on the tray's thread by [`Tray::build`]; None on every other.
    static ICON: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
}

fn tooltip(text: &str) -> &str {
    if text.is_empty() { "Blitznir" } else { text }
}

struct Shown {
    phase: Phase,
    /// The title (macOS) and tooltip: the phase's, or a message.
    text: String,
    /// A flash is on screen until then.
    flash_until: Option<Instant>,
    /// Long work with no window (an agent's turn): its title while idle.
    working: Option<&'static str>,
}

/// What the menu shows, gathered off the tray's thread.
struct MenuData {
    missing: Vec<&'static str>,
    at_login: bool,
    /// There is a paste-back to take back.
    undo: bool,
    /// `[wake] enabled`.
    hands: bool,
    /// An agent's turn runs: Stop offered.
    agent: bool,
    /// An agent's turn is over: its answer offered.
    result: bool,
    /// A dictation records: Stop offered (a hands-free one may not hear its stop phrase).
    recording: bool,
}

pub struct Tray {
    platform: Arc<dyn Platform>,
    shown: Mutex<Shown>,
    /// Set once both exist: the panel answers in the tray, the tray opens it.
    panel: OnceLock<Weak<Panel>>,
    /// Weak: the dictator's notes hold the tray.
    dictator: OnceLock<Weak<Dictator>>,
    /// [`glow_frames`], decoded once.
    glow: Vec<Icon>,
    #[cfg(target_os = "macos")]
    proxy: LaunchProxy,
}

impl Tray {
    pub fn new(platform: Arc<dyn Platform>, proxy: LaunchProxy) -> Arc<Tray> {
        #[cfg(target_os = "linux")]
        drop(proxy); // glib reaches Freya's GTK thread by itself
        Arc::new(Tray {
            platform,
            shown: Mutex::new(Shown {
                phase: Phase::Loading,
                text: title(Phase::Loading).into(),
                flash_until: None,
                working: None,
            }),
            panel: OnceLock::new(),
            dictator: OnceLock::new(),
            glow: glow_frames(),
            #[cfg(target_os = "macos")]
            proxy,
        })
    }

    pub fn set_panel(&self, panel: &Arc<Panel>) {
        let _ = self.panel.set(Arc::downgrade(panel));
        self.refresh();
    }

    pub fn set_dictator(&self, dictator: &Arc<Dictator>) {
        let _ = self.dictator.set(Arc::downgrade(dictator));
    }

    fn panel(&self) -> Option<Arc<Panel>> {
        self.panel.get()?.upgrade()
    }

    /// Freya calls this once, on the tray's thread; it shows what the
    /// updates posted before it would have shown.
    pub fn build(&self) -> TrayIcon {
        let (phase, text) = {
            let shown = lock(&self.shown);
            (shown.phase, shown.text.clone())
        };
        // a template on macOS: drawn light or dark to suit the menu bar
        #[cfg(target_os = "macos")]
        let builder = TrayIconBuilder::new().with_icon_templated(state_icon(phase));
        #[cfg(target_os = "linux")]
        let builder = TrayIconBuilder::new().with_icon(state_icon(phase));
        let builder = builder
            .with_tooltip(tooltip(&text))
            .with_menu(Box::new(build_menu(&self.menu_data())));
        #[cfg(target_os = "macos")]
        let builder = builder.with_title(&text);
        let tray = builder
            .build()
            .expect("the status item: Freya takes no error here");
        ICON.set(Some(tray.clone()));
        log::info!("tray ready");
        tray
    }

    /// Run `f` on the tray's thread. Before [`Tray::build`] it does nothing.
    fn on_icon(&self, f: impl FnOnce(&TrayIcon) + Send + 'static) {
        let run = move || {
            ICON.with_borrow(|icon| {
                if let Some(icon) = icon {
                    f(icon);
                }
            });
        };
        #[cfg(target_os = "macos")]
        drop(self.proxy.post_callback(move |_| run()));
        #[cfg(target_os = "linux")]
        gtk::glib::idle_add_once(run);
    }

    /// Put `text` in the menu bar as is (download progress, errors that stay).
    pub fn show(&self, text: &str) {
        lock(&self.shown).text = text.into();
        let text = text.to_string();
        // when it was asked and when the main loop got to it: the menu bar
        // showed "Listening…" late after "hey blitz"
        log::debug!(target: blitznir_core::SAID, "tray: {text:?} asked");
        self.on_icon(move |icon| {
            log::debug!(target: blitznir_core::SAID, "tray: {text:?} shown");
            #[cfg(target_os = "macos")]
            icon.set_title(Some(&text));
            let _ = icon.set_tooltip(Some(tooltip(&text)));
        });
    }

    pub fn set_phase(&self, phase: Phase) {
        let mut shown = lock(&self.shown);
        let recording = |p| matches!(p, Phase::Live | Phase::Batch);
        let menu = recording(shown.phase) != recording(phase);
        shown.phase = phase;
        let (flashing, text) = (shown.flash_until.is_some(), shown.title());
        drop(shown);
        #[cfg(target_os = "linux")]
        self.on_icon(move |icon| drop(icon.set_icon(Some(state_icon(phase)))));
        if !flashing {
            self.show(text);
        }
        if menu {
            self.refresh(); // its Stop recording comes or goes
        }
    }

    /// A message for [`FLASH`]; then the state's title comes back.
    pub fn flash(self: &Arc<Self>, msg: &'static str) {
        let until = Instant::now() + FLASH;
        lock(&self.shown).flash_until = Some(until);
        self.show(msg);
        let me = self.clone();
        thread::spawn(move || {
            thread::sleep(FLASH);
            let mut shown = lock(&me.shown);
            if shown.flash_until == Some(until) {
                shown.flash_until = None;
                let text = shown.title();
                drop(shown);
                me.show(text);
            }
        });
    }

    /// Lightning: the hammer at glow `level`, 0 (the idle icon) to [`GLOW_PEAK`].
    pub fn glow(&self, level: usize) {
        if let Some(img) = self.glow.get(level).cloned() {
            // plain set_icon drops the template flag: black in a dark menu bar
            #[cfg(target_os = "macos")]
            self.on_icon(move |icon| drop(icon.set_icon_templated(Some(img))));
            #[cfg(target_os = "linux")]
            drop(img); // no frames there (glow_frames)
        }
    }

    /// The status item's top left and height in physical pixels of its
    /// screen's scale; None where the tray does not say (Linux). Never on the
    /// tray's thread: it waits for it.
    pub fn rect(&self) -> Option<((f64, f64), f64)> {
        if cfg!(target_os = "linux") {
            return None;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.on_icon(move |icon| {
            let _ = tx.send(icon.rect());
        });
        let r = rx.recv_timeout(ASK_WAIT).ok().flatten()?;
        Some(((r.position.x, r.position.y), f64::from(r.size.height)))
    }

    /// A dictation ended: the menu's Undo, and its rewrite (the panel's,
    /// when `[dictation] rewrite` is set).
    pub fn dictated(&self, text: String, shown: bool) {
        self.refresh();
        if let Some(p) = self.panel() {
            p.rewrite_dictation(text, shown);
        }
    }

    /// Rebuild the menu: after a dictation, a permission change, a toggle.
    pub fn refresh(&self) {
        let data = self.menu_data();
        self.on_icon(move |icon| icon.set_menu(Some(Box::new(build_menu(&data)))));
    }

    fn menu_data(&self) -> MenuData {
        MenuData {
            missing: self.platform.missing_permissions(),
            at_login: autostart::enabled(),
            undo: self.panel().is_some_and(|p| p.can_undo()),
            hands: self.panel().is_some_and(|p| p.hands_free()),
            agent: self.panel().is_some_and(|p| p.agent_running()),
            result: self.panel().is_some_and(|p| p.agent_result().is_some()),
            recording: matches!(lock(&self.shown).phase, Phase::Live | Phase::Batch),
        }
    }

    /// A menu click, on the event loop's thread.
    pub fn on_event(self: &Arc<Self>, ev: TrayEvent, ctx: &mut RendererContext) {
        let TrayEvent::Menu(MenuEvent { id }) = ev else {
            return;
        };
        match id.0.as_str() {
            "quit" => ctx.exit(),
            // the app in front keeps focus while the menu is open: ⌘C reaches it
            "panel" | "settings" => {
                if let Some(p) = self.panel() {
                    p.open_from_tray(id.0 == "settings");
                }
            }
            "undo" => {
                if let Some(p) = self.panel() {
                    p.undo();
                }
            }
            "hands" => {
                if let Some(p) = self.panel() {
                    p.set_hands_free(!p.hands_free());
                }
            }
            "agent-result" => {
                if let Some(p) = self.panel() {
                    p.show_agent_result();
                }
            }
            "stop-recording" => {
                if let Some(d) = self.dictator.get().and_then(Weak::upgrade) {
                    d.stop();
                }
            }
            "agent-stop" => {
                if let Some(p) = self.panel() {
                    p.stop_agent();
                }
            }
            "login" => {
                let on = !autostart::enabled();
                match autostart::set(on) {
                    Ok(()) => log::info!("start at login: {on}"),
                    Err(e) => log::error!("start at login: {e}"),
                }
                self.refresh();
            }
            id => {
                if let Some(url) = id.strip_prefix("perm:").and_then(platform::permission_help)
                    && let Err(e) = self.platform.open_url(url)
                {
                    log::error!("{url}: {e}");
                }
            }
        }
    }
}

/// On the tray's thread: muda builds its native menus there.
fn build_menu(d: &MenuData) -> Menu {
    let menu = Menu::new();
    if let Err(e) = fill(&menu, d) {
        log::error!("tray menu: {e}");
    }
    menu
}

fn fill(menu: &Menu, d: &MenuData) -> menu::Result<()> {
    let item = |id: String, text: &str| MenuItem::with_id(id, text, true, None);
    for name in &d.missing {
        // Linux has no pane to open: say what is missing, greyed out
        let pane = platform::permission_help(name).is_some();
        let text = if pane {
            format!("Grant {name}…")
        } else {
            format!("Missing: {name} (see the README)")
        };
        menu.append(&MenuItem::with_id(format!("perm:{name}"), text, pane, None))?;
    }
    if !d.missing.is_empty() {
        menu.append(&PredefinedMenuItem::separator())?;
    }
    if d.recording {
        menu.append(&item("stop-recording".into(), "Stop recording"))?;
        menu.append(&PredefinedMenuItem::separator())?;
    }
    if d.agent {
        menu.append(&item("agent-stop".into(), "Stop computer use"))?;
    }
    if d.result {
        menu.append(&item("agent-result".into(), "Show computer use result"))?;
    }
    if d.agent || d.result {
        menu.append(&PredefinedMenuItem::separator())?;
    }
    // the window: rewrite, translate and chat about the selection, the chats
    menu.append(&item("panel".into(), "Open Blitznir"))?;
    let undo = MenuItem::with_id("undo", "Undo last replace", d.undo, None);
    menu.append(&undo)?;
    let login = CheckMenuItem::with_id("login", "Start at login", true, d.at_login, None);
    menu.append(&login)?;
    let hands = CheckMenuItem::with_id("hands", "Hands-free", true, d.hands, None);
    menu.append(&hands)?;
    // the panel's Settings tab, where Save validates: never the file behind its back
    menu.append(&item("settings".into(), "Settings…"))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id("quit", "Quit Blitznir", true, None))
}
