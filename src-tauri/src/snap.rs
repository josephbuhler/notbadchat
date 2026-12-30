//! Windows shows its snap layouts only over a button that says it is the maximize button, and a web page can't.
//! So an empty native window lies over the page's own button, says it, and passes hover and clicks on.
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use tauri::{AppHandle, Emitter, Manager};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::ValidateRect,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

// The size of .bar button in ui/src/styles.css. Close is last, so maximize is second from the right.
const WIDTH: i32 = 46;
const HEIGHT: i32 = 40;

static BUTTON: AtomicIsize = AtomicIsize::new(0);
static HOVER: AtomicBool = AtomicBool::new(false);
static PRESSED: AtomicBool = AtomicBool::new(false);
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

pub fn install(app: &AppHandle) {
    let Some(parent) = app.get_webview_window("main").and_then(|w| w.hwnd().ok()) else { return };
    let _ = APP.set(app.clone());
    unsafe {
        let module = GetModuleHandleW(None).map(|m| HINSTANCE(m.0)).unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(answer), hInstance: module, lpszClassName: w!("NotBadChatMaximize"), ..Default::default() };
        RegisterClassW(&class);
        let style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS;
        if let Ok(b) = CreateWindowExW(Default::default(), class.lpszClassName, w!("Maximize"), style, 0, 0, 0, 0, Some(parent), None, Some(module), None) {
            BUTTON.store(b.0 as isize, Relaxed);
        }
    }
    place();
}

/// Keeps the native window over the button. Call it when the window changes size or scale.
pub fn place() {
    let button = HWND(BUTTON.load(Relaxed) as _);
    if button.is_invalid() {
        return;
    }
    unsafe {
        let Ok(parent) = GetParent(button) else { return };
        let mut r = RECT::default();
        if GetClientRect(parent, &mut r).is_err() {
            return;
        }
        let px = |n: i32| n * GetDpiForWindow(parent) as i32 / 96;
        let _ = SetWindowPos(button, Some(HWND_TOP), r.right - px(WIDTH * 2), 0, px(WIDTH), px(HEIGHT), SWP_NOACTIVATE);
    }
}

fn hover(on: bool) {
    if HOVER.swap(on, Relaxed) != on
        && let Some(app) = APP.get()
    {
        let _ = app.emit("maximize-hover", on);
    }
}

unsafe extern "system" fn answer(button: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => return LRESULT(HTMAXBUTTON as isize),
            WM_NCMOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: button,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut t);
                hover(true);
            }
            WM_NCMOUSELEAVE => {
                PRESSED.store(false, Relaxed);
                hover(false);
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                PRESSED.store(true, Relaxed);
                return LRESULT(0);
            }
            WM_NCLBUTTONUP => {
                if PRESSED.swap(false, Relaxed)
                    && let Ok(parent) = GetParent(button)
                {
                    let how = if IsZoomed(parent).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                    let _ = ShowWindow(parent, how);
                }
                return LRESULT(0);
            }
            // Nothing is drawn, so the page's button shows through.
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(button), None);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(button, msg, w, l)
    }
}
