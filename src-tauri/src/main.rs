#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The window around the core: commands, notifications, tray, and camera permission.
mod ring;
#[cfg(feature = "selftest")]
mod selftest;
#[cfg(windows)]
mod snap;
mod update;

use notbadchat_core::{Node, Options, default_dir};
use serde_json::Value;
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State, WindowEvent,
    async_runtime::block_on,
    webview::{PermissionKind, PermissionResponse},
};
use tauri_plugin_notification::NotificationExt;

/// The core, or the reason it could not start, which the window then shows.
pub struct Core(Result<Node, String>);

#[tauri::command]
async fn api(core: State<'_, Core>, cmd: String, args: Value) -> Result<Value, String> {
    let node = core.0.as_ref().map_err(Clone::clone)?;
    node.handle(&cmd, args).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn cli_path() -> String {
    let name = if cfg!(windows) { "notbadchat.exe" } else { "notbadchat" };
    std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join(name).display().to_string()))
        .unwrap_or_else(|| name.into())
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Names only. Message text never leaves the window.
fn notice(ev: &Value) -> Option<String> {
    let from = ev["from"].as_str().unwrap_or("A friend");
    match ev["type"].as_str()? {
        "messages" if ev["incoming"].is_object() => Some(match ev["incoming"]["ai"]["name"].as_str() {
            Some(ai) => format!("New message from {from}'s AI, {ai}"),
            None => format!("New message from {from}"),
        }),
        "request" => Some(format!("{from} wants to be friends")),
        "approval" => Some(format!("{} has a message for {from}. Approve it in NotBadChat", ev["ai"].as_str().unwrap_or("Your AI"))),
        _ => None,
    }
}

async fn forward(app: AppHandle, node: Node) {
    let mut events = node.events();
    loop {
        let ev = match events.recv().await {
            Ok(ev) => ev,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(_) => return,
        };
        ring::on_event(&app, &ev);
        if let Some(text) = notice(&ev) {
            ring::message(&app);
            if !app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false)) {
                let _ = app.notification().builder().title("NotBadChat").body(text).show();
            }
        }
        let _ = app.emit("notbadchat", ev);
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::{
        menu::{Menu, MenuItem},
        tray::{TrayIconBuilder, TrayIconEvent},
    };
    let open = MenuItem::with_id(app, "open", "Open NotBadChat", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit NotBadChat", true, None::<&str>)?;
    let mut t = TrayIconBuilder::new()
        .tooltip("NotBadChat")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|t, e| {
            if cfg!(windows) && matches!(e, TrayIconEvent::DoubleClick { .. }) {
                show(t.app_handle());
            }
        });
    if let Some(i) = app.default_window_icon() {
        t = t.icon(i.clone());
    }
    t.build(app)?;
    Ok(())
}

/// The app's own page, which is the only one its windows may show.
fn is_home(url: &tauri::Url) -> bool {
    let dev = cfg!(debug_assertions) && url.host_str() == Some("localhost") && url.port() == Some(5173);
    dev || match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https" => url.host_str() == Some("tauri.localhost") && url.port().is_none(),
        _ => url.as_str() == "about:blank",
    }
}

fn stay_home() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("stay-home").on_navigation(|_, url| is_home(url)).build()
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Ready::default())
        .manage(ring::Ring::default())
        .plugin(stay_home())
        // Only NotBadChat's own page runs in this window, see `stay_home`, so calls do not need a second question.
        .on_permission_request(|_, kind| match kind {
            PermissionKind::Camera | PermissionKind::Microphone => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        })
        .invoke_handler(tauri::generate_handler![
            api,
            cli_path,
            ring::call_state,
            ring::set_sounds,
            ring::popup_ready,
            ring::popup_choice,
            ring::popup_open_app,
            ring::popup_say,
            update::update_info,
            update::update_check,
            update::update_install,
            #[cfg(feature = "selftest")]
            selftest::selftest_log,
            #[cfg(feature = "selftest")]
            selftest::selftest_mock_devices
        ])
        .on_page_load(|_w, _p| {
            #[cfg(feature = "selftest")]
            if _w.label() == "main" {
                selftest::run(_w, _p);
            } else {
                let _ = _w.eval(include_str!("../../e2e/real/copy.js"));
            }
        })
        .setup(|app| {
            let core = block_on(Node::open(Options { dir: default_dir(), ..Default::default() }));
            if let Ok(node) = &core {
                tauri::async_runtime::spawn(forward(app.handle().clone(), node.clone()));
            }
            app.manage(Core(core.map_err(|e| e.to_string())));
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            tray(app)?;
            #[cfg(windows)]
            snap::install(app.handle());
            tauri::async_runtime::spawn(update::watch(app.handle().clone()));
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() != "main" {
                return;
            }
            #[cfg(windows)]
            if matches!(e, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }) {
                snap::place();
            }
            // Closing hides the window, so messages and calls still arrive. Quit is in the tray.
            if let WindowEvent::CloseRequested { api, .. } = e
                && cfg!(any(target_os = "macos", target_os = "windows"))
            {
                let _ = w.hide();
                api.prevent_close();
            }
        })
        .build(tauri::generate_context!())
        .expect("NotBadChat could not start");
    app.run(|app, e| match e {
        RunEvent::Exit => update::leave(app),
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show(app),
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::is_home;

    #[test]
    fn only_the_apps_own_page_may_open() {
        let ok = |u: &str| is_home(&u.parse().unwrap());
        assert!(ok("tauri://localhost/index.html?popup=ring") && ok("http://tauri.localhost/") && ok("https://tauri.localhost/index.html"));
        for u in ["https://example.com/", "http://tauri.localhost.example.com/", "http://tauri.localhost:81/", "file:///tmp/a.html", "data:text/html,x", "http://localhost/", "tauri://example.com/"] {
            assert!(!ok(u), "{u}");
        }
    }
}
