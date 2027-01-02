#![windows_subsystem = "windows"]

mod apps;
mod commands;
mod logger;
mod nv_drs;
mod tasks;
mod tools;

use tauri::{Emitter, Manager};

fn main() {
    logger::init();
    logger::write_trace(logger::Level::Info, "启动 Tauri v2 液态玻璃界面");

    tauri::Builder::default()
        .setup(|app| {
            // Rely on Tauri `transparent: true` + WebView2 per-pixel alpha with CSS
            // `border-radius: 20px` on `.app-shell` so all four corners are cleanly
            // anti-aliased without `apply_acrylic` painting a square HWND backdrop.
            let _ = app.get_webview_window("main");

            // Background environment probe (system snapshot, recording path, installed apps)
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let snap = logger::collect_system_snapshot(tasks::ps);
                for line in snap {
                    logger::write_trace(logger::Level::Info, &line);
                }
                let rec = tools::get_nvidia_recording_path();
                if let Ok(mut c) = commands::init_probe_cache().lock() {
                    c.rec_path = Some(rec.clone());
                }
                let _ = handle.emit("rec-path", rec);
                let mig = tools::default_migrate_root();
                if let Ok(mut c) = commands::init_probe_cache().lock() {
                    c.migrate_dest = Some(mig.clone());
                }
                let _ = handle.emit("migrate-dest", mig);
                let installed: Vec<bool> = (0..apps::APP_COUNT).map(apps::is_app_installed).collect();
                if let Ok(mut c) = commands::init_probe_cache().lock() {
                    c.apps_installed = Some(installed.clone());
                }
                let _ = handle.emit("apps-installed", installed);
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_init_state,
            commands::run_opt_steps,
            commands::run_apps_install,
            commands::open_app_site,
            commands::open_repo_url,
            commands::bsod_scan,
            commands::open_minidump,
            commands::rec_refresh,
            commands::rec_migrate,
            commands::npi_prepare,
            commands::npi_open_gui,
            commands::get_npi_profiles,
            commands::npi_scan,
            commands::npi_query_status,
            commands::npi_apply,
            commands::migrate_scan,
            commands::migrate_folders_batch,
            commands::open_folder,
            commands::clean_system_cache,
            commands::scan_c_bloated,
            commands::dx_smart_repair,
            commands::dx_full_repair,
            commands::sfc_repair,
            commands::tb_launch,
            commands::tb_stop,
            commands::tb_open_dir,
            commands::ddu_launch,
            commands::nv_panel_repair,
            commands::hibit_launch,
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
