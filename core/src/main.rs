#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

mod thumb;
mod assoc;
mod native;
mod system_theme;
#[cfg(windows)]
mod thumb_server;

// ---- constants (mirrors FILE_TYPES in old main.js) --------------------
const MODEL_EXTS: &[&str] = &["glb", "gltf", "obj", "fbx", "stl", "ply", "dae", "3ds"];

struct PendingFiles(Mutex<Vec<String>>);

/// Labels of the windows whose page has asked for its initial file. Only
/// from then on does the page hear an `open-file` event; before that a file
/// goes to PendingFiles, where the page fetches it.
struct ReadyWindows(Mutex<Vec<String>>);

fn is_window_ready(app: &AppHandle, label: &str) -> bool {
    app.try_state::<ReadyWindows>()
        .map(|state| state.0.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|l| l == label))
        .unwrap_or(false)
}

fn set_window_ready(app: &AppHandle, label: &str, ready: bool) {
    if let Some(state) = app.try_state::<ReadyWindows>() {
        let mut labels = state.0.lock().unwrap_or_else(|e| e.into_inner());
        labels.retain(|l| l != label);
        if ready {
            labels.push(label.to_string());
        }
    }
}

/// Set once setup has created the main window (macOS delivers the files of
/// a cold start before that).
#[cfg(target_os = "macos")]
static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn push_pending_file(app: &AppHandle, file: String) {
    if let Some(state) = app.try_state::<PendingFiles>() {
        if let Ok(mut pending) = state.0.lock() {
            pending.push(file);
        }
    }
}

fn is_supported_model(p: &str) -> bool {
    Path::new(p)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| MODEL_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn find_model_arg(args: &[String]) -> Option<String> {
    args.iter()
        .skip(1)
        .find(|a| !a.starts_with('-') && is_supported_model(a))
        .cloned()
}

/// A second instance's relative path is relative to its own working
/// directory, not to ours.
fn resolve_against(cwd: &str, file: String) -> String {
    if cwd.is_empty() || Path::new(&file).is_absolute() {
        return file;
    }
    Path::new(cwd).join(&file).to_string_lossy().into_owned()
}

#[derive(Clone)]
struct ThumbnailRequest {
    input: String,
    output: String,
    software: bool,
    size: u32,
    /// --light / --dark; otherwise the system theme.
    light: Option<bool>,
}

fn get_thumbnail_request(args: &[String]) -> Option<ThumbnailRequest> {
    let i = args
        .iter()
        .position(|a| a == "3dv-thumbnail" || a == "--3dv-thumbnail")?;
    let input = args.get(i + 1)?.clone();
    let output = args.get(i + 2)?.clone();
    let software = args.iter().any(|a| a == "--3dv-software");
    // --size N: the freedesktop thumbnailer passes the size the file manager
    // wants (%s: 128, 256, 512 or 1024).
    let size = args
        .iter()
        .position(|a| a == "--size")
        .and_then(|j| args.get(j + 1))
        .and_then(|s| s.parse::<u32>().ok())
        .map_or(native::THUMB_SIZE, |s| s.clamp(32, 1024));
    let light = if args.iter().any(|a| a == "--light") {
        Some(true)
    } else if args.iter().any(|a| a == "--dark") {
        Some(false)
    } else {
        None
    };
    Some(ThumbnailRequest {
        input,
        output,
        software,
        size,
        light,
    })
}

// ---- settings (app_data_dir/settings.json, atomic write) --------------
fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("settings.json"))
}

fn read_settings_file(path: &Path) -> serde_json::Value {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => return serde_json::json!({}),
    };
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    if raw.trim().is_empty() {
        return serde_json::json!({});
    }
    match serde_json::from_str(&raw) {
        Ok(serde_json::Value::Object(_)) => serde_json::from_str(raw).unwrap(),
        _ => serde_json::json!({}),
    }
}

fn write_settings_atomic(path: &Path, value: &serde_json::Value) -> bool {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let data = serde_json::to_string_pretty(value).unwrap_or_default();
    if std::fs::write(&tmp, data).is_err() {
        return false;
    }
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

#[tauri::command]
fn get_settings(app: AppHandle) -> serde_json::Value {
    match settings_path(&app) {
        Some(p) => read_settings_file(&p),
        None => serde_json::json!({}),
    }
}

/// Serialises read-modify-write of settings.json between windows.
static SETTINGS_LOCK: Mutex<()> = Mutex::new(());

#[tauri::command]
fn set_settings(app: AppHandle, patch: serde_json::Value) -> bool {
    let path = match settings_path(&app) {
        Some(p) => p,
        None => return false,
    };
    let written = {
        let _guard = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut current = read_settings_file(&path);
        if let (Some(dst), Some(src)) = (current.as_object_mut(), patch.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
        write_settings_atomic(&path, &current)
    };
    // Every viewer window follows a change made in one of them (theme,
    // background, grid...). lastDir is the open dialog's own business.
    if let Some(src) = patch.as_object() {
        let shared: serde_json::Map<_, _> = src.iter().filter(|(k, _)| k.as_str() != "lastDir").map(|(k, v)| (k.clone(), v.clone())).collect();
        if !shared.is_empty() {
            let _ = app.emit("settings-changed", serde_json::Value::Object(shared));
        }
    }
    written
}

/// The author's PayPal donation page (Settings > About), as in Farba. The
/// address is fixed here, so the page cannot open arbitrary URLs.
const DONATE_URL: &str = "https://www.paypal.com/donate/?business=sergiisidko%40gmail.com&currency_code=USD";

#[tauri::command]
fn open_donate(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(DONATE_URL, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn file_size(path: String) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| m.len())
}

// Window backgrounds before the page paints, per theme (app.css --bg-app).
const BACKGROUND_DARK: tauri::window::Color = tauri::window::Color(0x1a, 0x1a, 0x1a, 0xff);
const BACKGROUND_LIGHT: tauri::window::Color = tauri::window::Color(0xe3, 0xe4, 0xe6, 0xff);

/// The theme setting: Some(true) dark, Some(false) light, None the system's.
fn theme_setting(app: &AppHandle) -> Option<bool> {
    let settings = settings_path(app).map(|p| read_settings_file(&p))?;
    match settings.get("theme").and_then(|v| v.as_str()) {
        Some("dark") => Some(true),
        Some("light") => Some(false),
        _ => None,
    }
}

#[tauri::command]
fn get_initial_file(app: AppHandle, window: tauri::Window, state: State<'_, PendingFiles>) -> Option<String> {
    // From here on the page listens for `open-file` itself.
    set_window_ready(&app, window.label(), true);
    let mut pending = state.0.lock().ok()?;
    if pending.is_empty() {
        None
    } else {
        Some(pending.remove(0))
    }
}

// A second instance, or macOS handing over a file (RunEvent::Opened in
// run_app): reuse the main window in single-window mode, otherwise open the
// file in a fresh viewer window.
fn open_in_viewer(app: &AppHandle, file: Option<String>) {
    let single = settings_path(app)
        .map(|p| read_settings_file(&p))
        .and_then(|s| s.get("singleWindow").and_then(|v| v.as_bool()))
        .unwrap_or(true);

    if single {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.set_focus();
            let _ = win.show();
            // emit() would broadcast to every viewer window; only main
            // should open the file.
            if let Some(f) = file {
                if is_window_ready(app, "main") {
                    let _ = win.emit_to("main", "open-file", f);
                } else if let Some(state) = app.try_state::<PendingFiles>() {
                    // The page is still loading and would miss the event:
                    // it fetches this file with get_initial_file instead.
                    // One window shows one model, so the latest replaces
                    // whatever was waiting.
                    let mut pending = state.0.lock().unwrap_or_else(|e| e.into_inner());
                    pending.clear();
                    pending.push(f);
                }
            }
            return;
        }
    }
    if let Some(f) = file {
        push_pending_file(app, f);
    }
    create_viewer_window(app);
}

fn create_viewer_window(app: &AppHandle) {
    let mut n = 2u32;
    let label = if app.get_webview_window("main").is_none() {
        "main".to_string()
    } else {
        loop {
            let candidate = format!("main-{n}");
            if app.get_webview_window(&candidate).is_none() {
                break candidate;
            }
            n += 1;
        }
    };
    // A label can be reused after its window closed; the new page has not
    // asked for its file yet.
    set_window_ready(app, &label, false);
    let dark = theme_setting(app);
    let builder = tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::App("index.html".into()))
        .title("3Dv")
        .inner_size(900.0, 680.0)
        .min_inner_size(400.0, 300.0)
        // No system frame: the page draws its own title bar and window
        // buttons (TitleBar.svelte, as in Hyper).
        .decorations(false)
        // The viewer's own background, so the window never flashes white
        // before the page paints.
        .background_color(if dark == Some(false) { BACKGROUND_LIGHT } else { BACKGROUND_DARK })
        .visible(false);
    let builder = match dark {
        Some(true) => builder.theme(Some(tauri::Theme::Dark)),
        Some(false) => builder.theme(Some(tauri::Theme::Light)),
        None => builder,
    };
    match builder.build() {
        Ok(win) => {
            // Following the system: its theme is only known once the
            // window exists.
            if dark.is_none() && matches!(win.theme(), Ok(tauri::Theme::Light)) {
                let _ = win.set_background_color(Some(BACKGROUND_LIGHT));
            }
            // The page shows the window after its first frame (App.svelte,
            // revealWindow); this is the safety net if it is slower or fails.
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                let _ = win.show();
            });
        }
        Err(e) => eprintln!("[Viewer] window build failed: {e}"),
    }
}

// Async, and the dialog on a blocking thread: a plain command runs on the
// main thread, where a blocking dialog freezes the window or (GTK, macOS)
// never returns at all.
#[tauri::command]
async fn show_open_dialog(app: AppHandle, window: tauri::Window) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || pick_model(app, window))
        .await
        .ok()
        .flatten()
}

fn pick_model(app: AppHandle, window: tauri::Window) -> Option<String> {
    let settings = match settings_path(&app) {
        Some(p) => read_settings_file(&p),
        None => serde_json::json!({}),
    };
    let start_dir = settings
        .get("lastDir")
        .and_then(|v| v.as_str())
        .filter(|d| Path::new(d).exists());

    let mut picker = window.dialog().file().add_filter("3D Models", MODEL_EXTS);
    if let Some(dir) = start_dir {
        picker = picker.set_directory(dir);
    }
    let picked: Option<FilePath> = picker.blocking_pick_file();
    let path = picked?.as_path()?.to_string_lossy().to_string();
    if let Some(parent) = Path::new(&path).parent() {
        let patch = serde_json::json!({ "lastDir": parent.to_string_lossy() });
        set_settings(app, patch);
    }
    Some(path)
}

// Off the main thread: it waits for reg.exe and regsvr32.
#[tauri::command]
async fn set_as_default(app: AppHandle) -> bool {
    tauri::async_runtime::spawn_blocking(move || assoc::set_as_default(&app))
        .await
        .unwrap_or(false)
}

// Large OBJ / PLY / STL files parse several times faster in Rust, off the UI
// thread (core/render/src/viewer.rs). The binary answer reaches JS as an
// ArrayBuffer, which loaders.ts turns into three.js objects.
#[tauri::command]
async fn load_model(path: String) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || dv3_render::viewer::load(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
        .map(tauri::ipc::Response::new)
        .map_err(|e| e.to_string())
}

// --- thumbnails -----------------------------------------------------------

// Linux only: puts a freshly opened model's thumbnail into the shared
// freedesktop cache, where every file manager finds it. Windows renders
// thumbnails on demand through the Explorer provider and keeps them in its
// own cache, and macOS has nothing that would read one.
#[tauri::command]
async fn generate_thumbnail(file_path: String) -> Result<bool, ()> {
    if !thumb::has_system_thumbnail_cache() || !is_supported_model(&file_path) {
        return Ok(false);
    }
    let path = PathBuf::from(&file_path);
    if thumb::has_fresh_thumbnail(&path) {
        return Ok(true);
    }
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(u64::MAX);
    if size > thumb::PREWARM_MAX_BYTES {
        return Ok(false);
    }
    // Off the async runtime: loading and drawing block.
    let stored = tauri::async_runtime::spawn_blocking(move || {
        native::render_png(&path, native::THUMB_SIZE, false, system_theme::is_light())
            .map(|png| thumb::store_thumbnail(&path, &png))
            .unwrap_or(false)
    })
    .await
    .unwrap_or(false);
    Ok(stored)
}

// `3Dv 3dv-thumbnail <model> <output.png> [--size N] [--light|--dark]
// [--3dv-software]`: renders one thumbnail and exits, without Tauri or a
// window. The Explorer provider runs it when the thumbnail server is
// unavailable, and Linux file managers through the freedesktop thumbnailer
// (linux/3dv.thumbnailer). The background follows the system theme unless
// --light / --dark says otherwise. Exit codes: 0 written, 1 the renderer
// failed, 2 the model gives no picture.
fn run_thumbnail_cli(req: ThumbnailRequest) -> ! {
    let input = Path::new(&req.input);
    if !input.is_file() {
        std::process::exit(2);
    }
    let light = req.light.unwrap_or_else(system_theme::is_light);
    let mut result = native::render_png(input, req.size, req.software, light);
    // A GPU that is there but fails (a file manager's sandbox without the
    // device nodes, a driver error): once more on the software rasterizer.
    if !req.software && result == Err(native::Failure::Renderer) {
        native::reset();
        result = native::render_png(input, req.size, true, light);
    }
    let code = match result {
        Ok(png) if thumb::write_file_atomic(Path::new(&req.output), &png) => 0,
        Ok(_) | Err(native::Failure::Renderer) => 1,
        Err(native::Failure::NoPicture) => 2,
    };
    std::process::exit(code);
}

fn run_app(initial: Option<String>) {
    let pending = Mutex::new(initial.into_iter().collect::<Vec<String>>());
    let builder = tauri::Builder::default()
        .manage(PendingFiles(pending))
        .manage(ReadyWindows(Mutex::new(Vec::new())))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_settings,
            get_initial_file,
            show_open_dialog,
            load_model,
            file_size,
            open_donate,
            generate_thumbnail,
            set_as_default
        ])
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let file = find_model_arg(&argv).map(|f| resolve_against(&cwd, f));
            open_in_viewer(app, file);
        }));

    let app = builder
        .setup(move |app| {
            let handle = app.handle().clone();
            // The main window is created here rather than from the config
            // ("create": false) so that it starts hidden with the viewer's
            // background, see create_viewer_window.
            create_viewer_window(&handle);
            #[cfg(target_os = "macos")]
            STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
            // Housekeeping, off the startup path.
            let profiles = app.path().app_local_data_dir().ok().map(|d| d.join("thumb-profiles"));
            std::thread::spawn(move || thumb::remove_legacy_cache(profiles));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to run 3Dv");

    app.run(|_app, _event| {
        #[cfg(target_os = "macos")]
        open_from_finder(_app, _event);
    });
}

// macOS hands over the files of Finder (a double click, "Open With", a drop
// on the Dock icon) as an event, never as arguments.
#[cfg(target_os = "macos")]
fn open_from_finder(app: &AppHandle, event: tauri::RunEvent) {
    let tauri::RunEvent::Opened { urls } = event else { return };
    for url in urls {
        let Ok(path) = url.to_file_path() else { continue };
        let file = path.to_string_lossy().into_owned();
        if !is_supported_model(&file) {
            continue;
        }
        if STARTED.load(std::sync::atomic::Ordering::SeqCst) {
            open_in_viewer(app, Some(file));
        } else {
            // Before setup: the main window it creates fetches the file
            // with get_initial_file.
            push_pending_file(app, file);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Explorer's thumbnail server: no Tauri, no window, see thumb_server.rs.
    #[cfg(windows)]
    if args.iter().any(|a| a == "3dv-thumbnail-server") {
        let software = args.iter().any(|a| a == "--3dv-software");
        std::process::exit(thumb_server::run(software));
    }
    if let Some(req) = get_thumbnail_request(&args) {
        run_thumbnail_cli(req);
    }
    run_app(find_model_arg(&args));
}
