//! What tells you about a call or a message: NotBadChat's own sounds, and a small popup in the corner of the
//! screen. It rings while the main window is not the one in use, and holds the call while that window is away.
use crate::show;
use serde_json::Value;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, async_runtime::spawn};

// As wide as .popup in ui/src/styles.css. The page says how high it is.
const WIDTH: f64 = 344.0;
const GAP: f64 = 16.0;
const LOOK_EVERY: Duration = Duration::from_millis(400);
/// A little longer than ui/src/call.ts rings, in case the page is asleep.
const RING_FOR: Duration = Duration::from_secs(55);

#[derive(Clone, PartialEq)]
struct Call {
    id: String,
    peer: String,
    video: bool,
}

/// What the main window is doing.
#[derive(Clone, PartialEq, Default)]
enum State {
    /// Its page can't answer a call yet.
    #[default]
    Starting,
    Free,
    Ringing(Call),
    InCall(Call),
}

#[derive(Default)]
pub struct Ring {
    state: Mutex<State>,
    silent: AtomicBool,
    popup: tokio::sync::Mutex<Option<(State, WebviewWindow)>>,
    opened: AtomicU32,
    /// The app that was in front when a call began to ring.
    #[cfg(target_os = "macos")]
    before: std::sync::atomic::AtomicI32,
}

fn set(app: &AppHandle, to: State) {
    let ring = app.state::<Ring>();
    let was = std::mem::replace(&mut *ring.state.lock().unwrap(), to.clone());
    if was == to {
        return;
    }
    match &to {
        State::Ringing(call) => {
            #[cfg(target_os = "macos")]
            ring.before.store(before::front(), Relaxed);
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
    place(app, to);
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
            set(&app, State::InCall(Call { id, peer, video }));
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

/// The popup has drawn itself this high, so it can be seen without a blank moment. It says so again when that changes.
#[tauri::command]
pub async fn popup_ready(window: WebviewWindow, height: f64) {
    let corner = fit(&window, height).ok().flatten();
    let _ = window.show();
    // Some systems forget where a hidden window was put.
    if let Some(at) = corner {
        let _ = window.set_position(at);
    }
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
    let now = app.state::<Ring>().state.lock().unwrap().clone();
    if let State::Ringing(c) = now {
        set(&app, if answer { State::InCall(c) } else { State::Free });
    }
    if answer {
        show(&app);
    } else {
        #[cfg(target_os = "macos")]
        before::back(app.state::<Ring>().before.load(Relaxed));
    }
    let _ = app.emit_to("main", "call-choice", answer);
}

#[tauri::command]
pub async fn popup_open_app(app: AppHandle) {
    show(&app);
}

/// Carries what the two pages tell each other: what the call looks like, one way, and what was clicked, the other way.
#[tauri::command]
pub async fn popup_say(app: AppHandle, window: WebviewWindow, message: Value) {
    let _ = app.emit(if window.label() == "main" { "to-popup" } else { "from-popup" }, message);
}

/// Opens and closes the popup for as long as this state lasts. It looks again and again, because a Mac says
/// nothing when a window is put away. Not on the main thread, where Windows can't open a window.
fn place(app: &AppHandle, state: State) {
    let app = app.clone();
    spawn(async move {
        let mut unneeded = 0;
        loop {
            place_now(&app, &mut unneeded).await;
            let lasts = matches!(state, State::Ringing(_) | State::InCall(_));
            if !lasts || *app.state::<Ring>().state.lock().unwrap() != state {
                return;
            }
            tokio::time::sleep(LOOK_EVERY).await;
        }
    });
}

async fn place_now(app: &AppHandle, unneeded: &mut u32) {
    let ring = app.state::<Ring>();
    let mut popup = ring.popup.lock().await;
    let main = app.get_webview_window("main");
    let front = main.as_ref().is_some_and(|w| w.is_focused().unwrap_or(false));
    let away = main.as_ref().is_some_and(|w| w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(true));
    let state = ring.state.lock().unwrap().clone();
    let want = match &state {
        State::Ringing(c) if !front => Some(c),
        State::InCall(c) if away => Some(c),
        _ => None,
    };
    if popup.as_ref().map(|p| &p.0) == want.map(|_| &state) {
        *unneeded = 0;
        return;
    }
    // Clicking the popup brings a Mac app to the front. The popup must stay until that click is finished.
    if want.is_none() && popup.as_ref().is_some_and(|p| p.0 == state) {
        *unneeded += 1;
        if *unneeded < 3 {
            return;
        }
    }
    if let Some((_, w)) = popup.take() {
        let _ = w.destroy();
        let _ = app.emit("from-popup", serde_json::json!({"type": "gone"}));
    }
    if let Some(c) = want {
        match open(app, c, matches!(state, State::Ringing(_)), ring.opened.fetch_add(1, Relaxed)) {
            Ok(w) => *popup = Some((state, w)),
            // The call must never be missed, so the main window comes forward instead.
            Err(_) => show(app),
        }
    }
}

fn open(app: &AppHandle, c: &Call, rings: bool, n: u32) -> tauri::Result<WebviewWindow> {
    // Both are plain letters and digits, but nothing from a friend goes into an address unchecked.
    let peer: String = c.peer.chars().filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c)).collect();
    let url = format!("index.html?popup={}&peer={peer}&video={}", if rings { "ring" } else { "call" }, c.video);
    let mut b = WebviewWindowBuilder::new(app, format!("call-{n}"), WebviewUrl::App(url.into()))
        .title(if rings { "Incoming call" } else { "Call" })
        .inner_size(WIDTH, 144.0)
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
    #[cfg(target_os = "macos")]
    w.with_webview(show_own_address)?;
    Ok(w)
}

/// The popup gets the picture of a call from the main window, inside this Mac. A page without a camera must
/// hide its address behind a name on the local network, and that waits for a permission it does not need.
#[cfg(target_os = "macos")]
fn show_own_address(v: tauri::webview::PlatformWebview) {
    use objc2::{msg_send, runtime::AnyObject, sel};
    unsafe {
        let view = v.inner() as *mut AnyObject;
        let config: *mut AnyObject = msg_send![view, configuration];
        let prefs: *mut AnyObject = msg_send![config, preferences];
        let there: bool = msg_send![prefs, respondsToSelector: sel!(_setICECandidateFilteringEnabled:)];
        if there {
            let _: () = msg_send![prefs, _setICECandidateFilteringEnabled: false];
        }
        #[cfg(feature = "selftest")]
        crate::selftest::selftest_log(format!("ADDRESS {there}"));
    }
}

/// Sets the height. The first time, it also puts the popup in the corner. Later it stays where it was dragged.
fn fit(w: &WebviewWindow, height: f64) -> tauri::Result<Option<PhysicalPosition<i32>>> {
    let (height, was) = (height.clamp(100.0, 600.0), w.inner_size()?);
    let k = w.scale_factor()?;
    w.set_size(LogicalSize::new(WIDTH, height))?;
    if w.is_visible()? {
        if cfg!(windows) {
            let at = w.outer_position()?;
            w.set_position(PhysicalPosition::new(at.x, at.y + was.height as i32 - (height * k) as i32))?;
        }
    } else if let Some(m) = w.primary_monitor()? {
        // Where each computer shows its own notifications: top right on a Mac, bottom right on Windows.
        let (area, k) = (m.work_area(), m.scale_factor());
        let x = area.position.x + area.size.width as i32 - ((WIDTH + GAP) * k) as i32;
        let y = if cfg!(target_os = "macos") {
            area.position.y + (GAP * k) as i32
        } else {
            area.position.y + area.size.height as i32 - ((height + GAP) * k) as i32
        };
        let at = PhysicalPosition::new(x, y);
        w.set_position(at)?;
        return Ok(Some(at));
    }
    Ok(None)
}

/// A click on the popup makes a Mac put NotBadChat in front. After Decline, the app you were in comes back.
#[cfg(target_os = "macos")]
mod before {
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};

    pub fn front() -> i32 {
        NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |a| a.processIdentifier())
    }

    pub fn back(pid: i32) {
        if pid != std::process::id() as i32
            && let Some(a) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        {
            a.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }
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
fn heard(_s: Option<Sound>, _ok: bool, _asked: std::time::Instant) {
    #[cfg(feature = "selftest")]
    if let Some(s) = _s {
        crate::selftest::selftest_log(format!("SOUND {} bytes, {} after {} ms", s.wav().len(), if _ok { "playing" } else { "refused" }, _asked.elapsed().as_millis()));
    }
}

/// The computer plays the sounds and not the page, so they also work while the window is hidden. One at a time.
#[cfg(windows)]
mod speaker {
    use super::*;
    use windows::{Win32::Media::Audio::*, core::PCWSTR};

    pub fn play(_: &AppHandle, s: Option<Sound>) {
        let asked = std::time::Instant::now();
        unsafe {
            let ok = match s {
                Some(s) => {
                    let again = if s.repeats() { SND_LOOP } else { SND_FLAGS(0) };
                    PlaySoundW(PCWSTR(s.wav().as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT | again)
                }
                None => PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)),
            };
            heard(s, ok.as_bool(), asked);
        }
    }
}

/// With the Mac's own player, as a program of its own: a Mac can take minutes to start its speakers when
/// something is wrong with them, and neither the app nor the sound of a call may wait for that.
#[cfg(target_os = "macos")]
mod speaker {
    use super::*;
    use std::{
        env, fs,
        process::{Child, Command},
        sync::{
            LazyLock,
            mpsc::{Receiver, RecvTimeoutError, Sender, channel},
        },
        thread,
        time::Instant,
    };

    static TO: LazyLock<Sender<Option<Sound>>> = LazyLock::new(|| {
        let (to, from) = channel();
        thread::spawn(move || run(from));
        to
    });

    pub fn play(_: &AppHandle, s: Option<Sound>) {
        let _ = TO.send(s);
    }

    fn start(s: Sound) -> std::io::Result<Child> {
        let file = env::temp_dir().join(format!("notbadchat-sound-{}.wav", s as u8));
        if fs::read(&file).ok().as_deref() != Some(s.wav()) {
            fs::write(&file, s.wav())?;
        }
        Command::new("/usr/bin/afplay").arg(file).spawn()
    }

    fn run(from: Receiver<Option<Sound>>) {
        let mut next = from.recv().ok();
        while let Some(s) = next {
            next = match s {
                Some(s) => sound(s, &from),
                None => from.recv().ok(),
            };
        }
    }

    /// Plays until the next wish comes, and returns that.
    fn sound(s: Sound, from: &Receiver<Option<Sound>>) -> Option<Option<Sound>> {
        let asked = Instant::now();
        let mut player = start(s);
        heard(Some(s), player.is_ok(), asked);
        loop {
            let Ok(p) = &mut player else { return from.recv().ok() };
            let got = from.recv_timeout(Duration::from_millis(50));
            let ended = p.try_wait();
            let over = !matches!(ended, Ok(None));
            if over {
                heard(Some(s), ended.is_ok_and(|e| e.is_some_and(|e| e.success())), asked);
            }
            match got {
                Err(RecvTimeoutError::Timeout) if over && s.repeats() => player = start(s),
                // A message sound is short. If it still plays now, the speakers are stuck.
                Err(RecvTimeoutError::Timeout) if !over && (s.repeats() || asked.elapsed() < Duration::from_secs(5)) => {}
                got => {
                    let _ = p.kill();
                    let _ = p.wait();
                    return match got {
                        Err(RecvTimeoutError::Timeout) => from.recv().ok(),
                        got => got.ok(),
                    };
                }
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod speaker {
    pub fn play(_: &super::AppHandle, _: Option<super::Sound>) {}
}
