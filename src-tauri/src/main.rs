#![windows_subsystem = "windows"]

mod apps;
mod commands;
mod logger;
mod tasks;
mod tools;

use tauri::{Emitter, Manager};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_WINDOW_CORNER_PREFERENCE,
};

fn main() {
    logger::init();
    logger::write_trace(logger::Level::Info, "启动 Tauri v2 液态玻璃界面");

    tauri::Builder::default()
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                // Native anti-aliased rounded corners on Windows 11 / Server 2025
                if let Ok(raw) = win.hwnd() {
                    let hwnd = HWND(raw.0 as usize as *mut _);
                    let pref = DWMWCP_ROUND;
                    unsafe {
                        let _ = DwmSetWindowAttribute(
                            hwnd,
                            DWMWA_WINDOW_CORNER_PREFERENCE,
                            &pref as *const _ as *const _,
                            std::mem::size_of_val(&pref) as u32,
                        );
                    }
                }
                // True desktop frosted acrylic transparency (gracefully ignored if unavailable)
                let _ = window_vibrancy::apply_acrylic(&win, Some((242, 246, 252, 56)));
            }

            // Background environment probe (system snapshot, recording path, installed apps)
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let snap = logger::collect_system_snapshot(tasks::ps);
                for line in snap {
                    logger::write_trace(logger::Level::Info, &line);
                }
                let rec = tools::get_nvidia_recording_path();
                let _ = handle.emit("rec-path", rec);
                let installed: Vec<bool> = (0..apps::APP_COUNT).map(apps::is_app_installed).collect();
                let _ = handle.emit("apps-installed", installed);
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_init_state,
            commands::run_opt_steps,
            commands::run_apps_install,
            commands::open_app_site,
            commands::bsod_scan,
            commands::open_minidump,
            commands::rec_refresh,
            commands::rec_migrate,
            commands::npi_prepare,
            commands::npi_open_gui,
            commands::npi_scan,
            commands::npi_apply,
            commands::get_log_export_text,
            commands::get_log_stats,
            commands::open_log_dir,
            commands::clear_log_view,
            commands::export_log_dialog,
            commands::pick_folder_dialog,
            commands::pick_exe_dialog,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
