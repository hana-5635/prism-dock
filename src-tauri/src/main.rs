#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, PhysicalPosition, State, WindowEvent};

const WIN_W: f64 = 880.0;
const WIN_H: f64 = 380.0;

const DEFAULT_CONFIG: &str = r#"{
  "theme": "night",
  "apps": [
    { "name": "开始", "icon": "◆", "gradient": "linear-gradient(135deg,#4fe0c0,#5fc9ff)", "path": "", "action": "panel", "running": true },
    { "name": "资源管理器", "icon": "▣", "gradient": "linear-gradient(135deg,#ffc266,#ff9f5a)", "path": "explorer.exe", "running": true },
    { "name": "记事本", "icon": "✎", "gradient": "linear-gradient(135deg,#e9f8f2,#8fb0a5)", "path": "notepad.exe", "running": false },
    { "name": "计算器", "icon": "＋", "gradient": "linear-gradient(135deg,#5fc9ff,#7a8aff)", "path": "calc.exe", "running": false },
    { "name": "画图", "icon": "◐", "gradient": "linear-gradient(135deg,#b48aff,#5fc9ff)", "path": "mspaint.exe", "running": false },
    { "name": "终端", "icon": "›_", "gradient": "linear-gradient(135deg,#2b4a44,#4fe0c0)", "path": "wt.exe", "running": false },
    { "name": "设置", "icon": "⚙", "gradient": "linear-gradient(135deg,#8fb0a5,#4fe0c0)", "path": "ms-settings:", "running": false }
  ]
}
"#;

/// Interactive rectangles in CSS pixels relative to the window,
/// reported by the frontend. The cursor poller uses them to toggle
/// click-through on the transparent parts of the window.
#[derive(Clone, Copy, Deserialize)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Default)]
struct HitState {
    rects: Vec<Rect>,
    ignoring: bool,
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("config.json"))
}

#[tauri::command]
fn get_config(app: AppHandle) -> Result<String, String> {
    let path = config_path(&app)?;
    if !path.exists() {
        fs::write(&path, DEFAULT_CONFIG).map_err(|e| e.to_string())?;
    }
    fs::read_to_string(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn config_file_path(app: AppHandle) -> Result<String, String> {
    Ok(config_path(&app)?.to_string_lossy().to_string())
}

fn expand_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            match std::env::var(name) {
                Ok(v) => out.push_str(&v),
                Err(_) => {
                    out.push('%');
                    out.push_str(name);
                    out.push('%');
                }
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

#[tauri::command]
fn launch_app(path: String) -> Result<(), String> {
    let target = expand_env(path.trim());
    if target.is_empty() {
        return Err("empty path".into());
    }
    // URI schemes (ms-settings:, https:, steam://, ...) go through the shell.
    let is_uri = target.contains("://")
        || target.starts_with("ms-settings:")
        || target.starts_with("ms-");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if is_uri {
            Command::new("cmd")
                .args(["/C", "start", "", &target])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| e.to_string())?;
        } else {
            // Split "program args..." naively; quoted paths are kept whole.
            let (prog, args) = split_command(&target);
            Command::new(&prog)
                .args(&args)
                .spawn()
                .map_err(|e| format!("无法启动 {prog}: {e}"))?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = is_uri;
        Err("launch_app is only supported on Windows".into())
    }
}

fn split_command(s: &str) -> (String, Vec<String>) {
    let s = s.trim();
    if let Some(stripped) = s.strip_prefix('"') {
        if let Some(end) = stripped.find('"') {
            let prog = stripped[..end].to_string();
            let args = stripped[end + 1..]
                .split_whitespace()
                .map(|a| a.to_string())
                .collect();
            return (prog, args);
        }
    }
    let mut parts = s.splitn(2, char::is_whitespace);
    let prog = parts.next().unwrap_or("").to_string();
    let args = parts
        .next()
        .map(|r| r.split_whitespace().map(|a| a.to_string()).collect())
        .unwrap_or_default();
    (prog, args)
}

#[tauri::command]
fn set_hit_rects(rects: Vec<Rect>, state: State<'_, Mutex<HitState>>) {
    if let Ok(mut s) = state.lock() {
        s.rects = rects;
    }
}

#[derive(Serialize)]
struct DockInfo {
    config_path: String,
}

#[tauri::command]
fn dock_info(app: AppHandle) -> Result<DockInfo, String> {
    Ok(DockInfo {
        config_path: config_path(&app)?.to_string_lossy().to_string(),
    })
}

fn position_bottom_center(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(Some(monitor)) = win.primary_monitor() {
            let scale = monitor.scale_factor();
            let size = monitor.size();
            let w = (WIN_W * scale).min(size.width as f64);
            let h = WIN_H * scale;
            let x = (size.width as f64 - w) / 2.0;
            let y = size.height as f64 - h;
            let _ = win.set_size(tauri::PhysicalSize::new(w as u32, h as u32));
            let _ = win.set_position(PhysicalPosition::new(x as i32, y as i32));
        }
    }
}

/// Poll the global cursor position and toggle click-through so the
/// transparent area of the window never blocks the desktop, while the
/// dock / panel / bottom hot-zone stay interactive.
fn spawn_cursor_poller(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let Some(win) = app.get_webview_window("main") else {
            continue;
        };
        if !win.is_visible().unwrap_or(false) {
            continue;
        }
        let (Ok(cursor), Ok(pos), Ok(scale)) = (
            app.cursor_position(),
            win.outer_position(),
            win.scale_factor(),
        ) else {
            continue;
        };
        let rel_x = (cursor.x - pos.x as f64) / scale;
        let rel_y = (cursor.y - pos.y as f64) / scale;
        let state = app.state::<Mutex<HitState>>();
        let mut guard = match state.lock() {
            Ok(g) => g,
            Err(_) => continue,
        };
        let inside = guard
            .rects
            .iter()
            .any(|r| rel_x >= r.x && rel_x <= r.x + r.w && rel_y >= r.y && rel_y <= r.y + r.h);
        let want_ignore = !inside;
        if want_ignore != guard.ignoring {
            guard.ignoring = want_ignore;
            let _ = win.set_ignore_cursor_events(want_ignore);
        }
    });
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.set_focus();
            }
        }))
        .manage(Mutex::new(HitState::default()))
        .invoke_handler(tauri::generate_handler![
            get_config,
            config_file_path,
            dock_info,
            launch_app,
            set_hit_rects
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            position_bottom_center(&handle);
            spawn_cursor_poller(handle.clone());

            // Tray icon: show/hide + quit. Closing the window only hides it.
            let show = MenuItem::with_id(app, "show", "显示 / 隐藏", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出 Prism Dock", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let mut tray = TrayIconBuilder::with_id("main")
                .menu(&menu)
                .tooltip("Prism Dock")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            if win.is_visible().unwrap_or(false) {
                                let _ = win.hide();
                            } else {
                                position_bottom_center(app);
                                let _ = win.show();
                            }
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Prism Dock");
}
