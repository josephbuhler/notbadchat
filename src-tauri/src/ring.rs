//! What tells you about a call or a message: NotBadChat's own sounds, and a small call popup in the corner
//! of the screen while the main window is not the one in use.
use crate::show;
use serde_json::Value;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, async_runtime::spawn};

// The size of .ringing in ui/src/styles.css.
const WIDTH: f64 = 344.0;
const HEIGHT: f64 = 144.0;
const GAP: f64 = 16.0;
/// A little longer than ui/src/call.ts rings, in case the page is asleep.
const RING_FOR: Duration = Duration::from_secs(55);

#[derive(Clone, PartialEq)]
struct Call {
    id: String,
    peer: String,
    video: bool,
}

/// What the main window is doing. It starts as busy, until its page can answer a call.
#[derive(Clone, PartialEq, Default)]
enum State {
    #[default]
    Busy,
    Free,
    Ringing(Call),
}

#[derive(Default)]
pub struct Ring {
    state: Mutex<State>,
    silent: AtomicBool,
    popup: tokio::sync::Mutex<Option<(String, WebviewWindow)>>,
    opened: AtomicU32,
}

fn set(app: &AppHandle, to: State) {
    let ring = app.state::<Ring>();
    let was = std::mem::replace(&mut *ring.state.lock().unwrap(), to.clone());
    if was == to {
        return;
    }
    match &to {
        State::Ringing(call) => {
            play(app, Sound::Ring);
            let (app, call) = (app.clone(), call.clone());
            spawn(async move {
                tokio::time::sleep(RING_FOR).await;
                let same = *app.state::<Ring>().state.lock().unwrap() == State::Ringing(call);
                if same {
                    set(&app, State::Free);
                }
            });
        }
        _ => stop(app),
    }
    place(app);
}

/// Hears every event before the page does, because a hidden page can be slow to wake up.
pub fn on_event(app: &AppHandle, ev: &Value) {
    if ev["type"] != "signal" {
        return;
    }
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let now = app.state::<Ring>().state.lock().unwrap().clone();
    match (ev["kind"].as_str(), now) {
        (Some("offer"), State::Free) if ev["data"]["sdp"].is_string() => {
            set(app, State::Ringing(Call { id: text(&ev["call"]), peer: text(&ev["peer"]), video: ev["data"]["video"] == true }));
        }
        (Some("end"), State::Ringing(c)) if ev["call"] == c.id.as_str() && ev["peer"] == c.peer.as_str() => set(app, State::Free),
        _ => {}
    }
}

/// One short sound for a message, a friend request or an AI that waits. Never over a call.
pub fn message(app: &AppHandle) {
    if *app.state::<Ring>().state.lock().unwrap() == State::Free {
        play(app, Sound::Message);
    }
}

/// The page says what its call is doing: "in" rings here, "out" rings there, "on" is any other call, "off" is none.
#[tauri::command]
pub async fn call_state(app: AppHandle, state: String, id: String, peer: String, video: bool) {
    match state.as_str() {
        "in" => set(&app, State::Ringing(Call { id, peer, video })),
        "off" => set(&app, State::Free),
        _ => {
            set(&app, State::Busy);
            if state == "out" { play(&app, Sound::Calling) } else { stop(&app) }
        }
    }
}

#[tauri::command]
pub async fn set_sounds(app: AppHandle, on: bool) {
    app.state::<Ring>().silent.store(!on, Relaxed);
    if !on {
        stop(&app);
    }
}

/// The popup has drawn itself, so it can be seen without a blank moment.
#[tauri::command]
pub async fn popup_ready(window: WebviewWindow) {
    let _ = window.show();
    #[cfg(feature = "selftest")]
    {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if let (Ok(p), Ok(s)) = (window.outer_position(), window.inner_size()) {
            crate::selftest::selftest_log(format!("POPUP {} {} {} {}", p.x, p.y, s.width, s.height));
        }
    }
}

#[tauri::command]
pub async fn popup_choice(app: AppHandle, answer: bool) {
    set(&app, State::Busy);
    if answer {
        show(&app);
    }
    let _ = app.emit_to("main", "call-choice", answer);
}

/// Opens or closes the popup, so that it is there only while a call rings and the main window is not in front.
pub fn place(app: &AppHandle) {
    let app = app.clone();
    // Not on the main thread: Windows can't open a window from inside its own events.
    spawn(async move {
        let ring = app.state::<Ring>();
        let mut popup = ring.popup.lock().await;
        let front = app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
        let want = match &*ring.state.lock().unwrap() {
            State::Ringing(c) if !front => Some(c.clone()),
            _ => None,
        };
        if popup.as_ref().map(|p| &p.0) == want.as_ref().map(|c| &c.id) {
            return;
        }
        if let Some((_, w)) = popup.take() {
            let _ = w.destroy();
        }
        if let Some(c) = want {
            let n = ring.opened.fetch_add(1, Relaxed);
            match open(&app, &c, n) {
                Ok(w) => *popup = Some((c.id, w)),
                // The call must never be missed, so the main window comes forward instead.
                Err(_) => show(&app),
            }
        }
    });
}

fn open(app: &AppHandle, c: &Call, n: u32) -> tauri::Result<WebviewWindow> {
    // Both are plain letters and digits, but nothing from a friend goes into an address unchecked.
    let peer: String = c.peer.chars().filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c)).collect();
    let url = format!("index.html?ringing={peer}&video={}", c.video);
    let mut b = WebviewWindowBuilder::new(app, format!("call-{n}"), WebviewUrl::App(url.into()))
        .title("Incoming call")
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        // It never takes the keyboard away from what you are doing.
        .focused(false)
        .focusable(false)
        .accept_first_mouse(true)
        .visible(false);
    // Windows wants the same browser settings in every window of an app.
    if let Some(args) = app.config().app.windows.first().and_then(|w| w.additional_browser_args.as_ref()) {
        b = b.additional_browser_args(args);
    }
    let w = b.build()?;
    if let Some(m) = app.primary_monitor()? {
        // Where each computer shows its own notifications: top right on a Mac, bottom right on Windows.
        let (area, k) = (m.work_area(), m.scale_factor());
        let x = area.position.x + area.size.width as i32 - ((WIDTH + GAP) * k) as i32;
        let y = if cfg!(target_os = "macos") {
            area.position.y + (GAP * k) as i32
        } else {
            area.position.y + area.size.height as i32 - ((HEIGHT + GAP) * k) as i32
        };
        w.set_position(PhysicalPosition::new(x, y))?;
    }
    Ok(w)
}

/// Made by scripts/sounds.mjs.
#[derive(Clone, Copy)]
enum Sound {
    Ring,
    Calling,
    Message,
}

impl Sound {
    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    fn wav(self) -> &'static [u8] {
        match self {
            Sound::Ring => include_bytes!("../sounds/ring.wav"),
            Sound::Calling => include_bytes!("../sounds/calling.wav"),
            Sound::Message => include_bytes!("../sounds/message.wav"),
        }
    }
    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    fn repeats(self) -> bool {
        !matches!(self, Sound::Message)
    }
}

fn play(app: &AppHandle, s: Sound) {
    if !app.state::<Ring>().silent.load(Relaxed) {
        speaker::play(app, Some(s));
    }
}

fn stop(app: &AppHandle) {
    speaker::play(app, None);
}

/// For the test on real machines.
#[cfg(any(windows, target_os = "macos"))]
fn heard(_s: Option<Sound>, _ok: bool) {
    #[cfg(feature = "selftest")]
    if let Some(s) = _s {
        crate::selftest::selftest_log(format!("SOUND {} bytes, {}", s.wav().len(), if _ok { "playing" } else { "refused" }));
    }
}

/// The computer plays the sounds and not the page, so they also work while the window is hidden. One at a time.
#[cfg(windows)]
mod speaker {
    use super::*;
    use windows::{Win32::Media::Audio::*, core::PCWSTR};

    pub fn play(_: &AppHandle, s: Option<Sound>) {
        unsafe {
            let ok = match s {
                Some(s) => {
                    let again = if s.repeats() { SND_LOOP } else { SND_FLAGS(0) };
                    PlaySoundW(PCWSTR(s.wav().as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT | again)
                }
                None => PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)),
            };
            heard(s, ok.as_bool());
        }
    }
}

#[cfg(target_os = "macos")]
mod speaker {
    use super::*;
    use objc2::{AnyThread, rc::Retained};
    use objc2_app_kit::NSSound;
    use objc2_foundation::NSData;
    use std::cell::RefCell;

    thread_local!(static PLAYING: RefCell<Option<Retained<NSSound>>> = const { RefCell::new(None) });

    pub fn play(app: &AppHandle, s: Option<Sound>) {
        let _ = app.run_on_main_thread(move || {
            let next = s.and_then(|s| {
                let sound = NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(s.wav()))?;
                sound.setLoops(s.repeats());
                Some(sound)
            });
            if let Some(old) = PLAYING.replace(next.clone()) {
                old.stop();
            }
            if let Some(sound) = next {
                heard(s, sound.play());
            }
        });
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod speaker {
    pub fn play(_: &super::AppHandle, _: Option<super::Sound>) {}
}
