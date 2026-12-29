//! Runs a script in the window and writes what it reports to a file. Only in a "selftest" build.
use std::{env, fs, io::Write};
use tauri::{
    Webview, WebviewWindow,
    webview::{PageLoadEvent, PageLoadPayload},
};

pub fn run(w: &Webview, p: &PageLoadPayload<'_>) {
    if !matches!(p.event(), PageLoadEvent::Finished) {
        return;
    }
    let config = serde_json::json!({
        "link": env::var("SELFTEST_LINK").ok(),
        "me": env::var("SELFTEST_NAME").unwrap_or_default(),
        "restart": env::var("SELFTEST_RESTART").is_ok(),
    });
    let js = include_str!("../../e2e/real/selftest.js");
    let _ = w.eval(format!("window.selftestConfig = {config};\n{js}"));
}

#[tauri::command]
pub fn selftest_log(text: String) {
    let path = env::var_os("SELFTEST_LOG").expect("SELFTEST_LOG names the file");
    let mut f = fs::OpenOptions::new().create(true).append(true).open(path).expect("the log opens");
    let _ = writeln!(f, "{text}");
}

/// A drawn camera and a beeping microphone, since the test machines have neither. Windows gets its own
/// from the browser arguments in e2e/real/windows.json.
#[tauri::command]
pub fn selftest_mock_devices(_w: WebviewWindow) {
    #[cfg(target_os = "macos")]
    _w.with_webview(|v| unsafe {
        use objc2::{msg_send, runtime::AnyObject};
        let view = v.inner() as *mut AnyObject;
        let config: *mut AnyObject = msg_send![view, configuration];
        let prefs: *mut AnyObject = msg_send![config, preferences];
        let _: () = msg_send![prefs, _setMockCaptureDevicesEnabled: true];
    })
    .expect("the web view is there");
}
