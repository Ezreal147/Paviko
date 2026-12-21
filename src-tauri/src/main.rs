#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod backend;
mod config;
mod model;
mod setup;
use backend::{Backend, Shared};
use model::Close;
use ns2_ble::desktop::Command;
use std::sync::atomic::Ordering::Relaxed;
use tauri::{
    AppHandle, Manager, WindowEvent,
    menu::MenuBuilder,
    tray::{TrayIconBuilder, TrayIconEvent},
};

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        if let Some(s) = app.try_state::<Shared>() {
            s.hidden.store(false, Relaxed);
        }
    }
}
fn tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("open", "显示窗口")
        .text("disconnect", "断开手柄")
        .separator()
        .text("quit", "完全退出")
        .build()?;
    TrayIconBuilder::with_id("pad")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Paviko")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|a, e| match e.id().as_ref() {
            "open" => show(a),
            "disconnect" => {
                let _ = a.state::<Shared>().send(Command::Disconnect);
            }
            "quit" => a.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|t, e| {
            if matches!(e, TrayIconEvent::DoubleClick { .. }) {
                show(t.app_handle())
            }
        })
        .build(app)?;
    Ok(())
}
fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|a, _, _| show(a)))
        .invoke_handler(tauri::generate_handler![
            backend::action,
            backend::ack,
            backend::subscribe,
            backend::save,
            setup::components,
            setup::install_component
        ])
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let state = Backend::start(
                dir.join("settings.json"),
                !std::env::args().any(|s| s == "--offline"),
            );
            app.manage(state.clone());
            if tray(app.handle()).is_err() {
                state.model.lock().unwrap().view.notice = "托盘不可用，关闭窗口将直接退出。".into();
            }
            Ok(())
        })
        .on_window_event(|win, event| {
            let Some(s) = win.try_state::<Shared>() else {
                return;
            };
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    let available = win.app_handle().tray_by_id("pad").is_some();
                    let action = s.model.lock().unwrap().close(available);
                    match action {
                        Close::Exit => (),
                        Close::Explain => api.prevent_close(),
                        Close::Hide => {
                            api.prevent_close();
                            if win.hide().is_ok() {
                                s.hidden.store(true, Relaxed);
                            }
                        }
                    }
                }
                WindowEvent::Resized(_) => s.hidden.store(
                    win.is_minimized().unwrap_or(false) || !win.is_visible().unwrap_or(true),
                    Relaxed,
                ),
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("启动 Paviko 失败");
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            let s = app.state::<Shared>();
            s.exiting.store(true, Relaxed);
            let _ = s.send(Command::Disconnect);
            tauri::async_runtime::block_on(s.output.shutdown());
        }
    });
}
