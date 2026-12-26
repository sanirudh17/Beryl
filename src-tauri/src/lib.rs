// SPDX-License-Identifier: AGPL-3.0-only
//! Beryl's app shell: settings, appearance probing, window material, and the typed commands
//! over the document engine (crate beryl-core).

/// WebView2 flags every Beryl window shares (they share one browser process, which refuses a
/// window with different flags). Agents keep working while Beryl is minimised or covered:
/// no timer throttling, no renderer backgrounding, no pause for an occluded window. The first
/// three disabled features are the ones wry turns off by default.
pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";

pub mod agents;
pub mod backup;
pub mod appearance;
pub mod board;
pub mod cli;
pub mod collab;
pub mod connect;
pub mod data;
mod design;
mod design_repo;
mod live_files;
mod drafts;
pub mod devices;
pub mod devserver;
pub mod documents;
mod edits;
pub mod export;
pub mod figma;
pub mod import;
pub mod library;
mod backdrop;
pub mod harness;
pub mod mcp;
pub mod render;
pub mod shader;
mod speech;
mod media;
pub mod repo;
pub mod review;
pub mod settings;
pub mod taste;
pub mod updates;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use appearance::AppearanceEnv;
use serde::{Deserialize, Serialize};
use settings::{Material, Settings, SettingsStore, ThemePref};
use specta::Type;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_specta::Event;

/// Shared app state.
pub struct AppState {
    store: SettingsStore,
    settings: Mutex<Settings>,
    env: Mutex<AppearanceEnv>,
    /// The material last drawn behind the main window, `(glass, dark)`, so a settings change that
    /// leaves it alone (accent, transparency) never clears and redraws Acrylic.
    applied: Mutex<Option<(bool, bool)>>,
}

impl AppState {
    pub fn online_assets(&self) -> bool {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .online_assets
    }

    pub fn library_without_asking(&self) -> bool {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).library_without_asking
    }

    pub fn agent_drafts(&self) -> bool {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).agent_drafts
    }

    pub fn measure_sites(&self) -> bool {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).measure_sites
    }
}

/// Sent to every window when settings change, so all views stay in step.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct SettingsChanged(pub Settings);

/// Sent when the OS appearance environment changes (theme, transparency, power, contrast).
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct AppearanceEnvChanged(pub AppearanceEnv);

#[tauri::command]
#[specta::specta]
fn get_settings(state: tauri::State<'_, Arc<AppState>>) -> Settings {
    state
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[tauri::command]
#[specta::specta]
async fn update_settings(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    settings: Settings,
) -> Result<Settings, String> {
    // Async, so the save and the window material never hold the UI thread while the page paints
    // the change (D-203): a theme switch used to stall the window for the length of both.
    let was_glass = state.applied.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|(g, _)| g);
    state.store.save(&settings).map_err(|e| e.to_string())?;
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings.clone();
    app.state::<Arc<harness::AgentManager>>().set_limit(settings.agent_limit);
    app.state::<Arc<documents::Workspace>>().set_auto_backup(settings.auto_backup.days());
    let glass_on = !was_glass && settings.material == Material::Glass;
    let shared = state.inner().clone();
    let handle = app.clone();
    if glass_on {
        // Turning Glass on: the page keeps its solid ground until this returns, so Acrylic must be
        // up first or the window shows clear for a moment.
        let (tx, rx) = tokio::sync::oneshot::channel();
        let _ = app.run_on_main_thread(move || {
            apply_material(&handle, &shared);
            let _ = tx.send(());
        });
        let _ = rx.await;
    } else {
        // Everything else: the page has already drawn the change; the window follows a frame later.
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || apply_material(&h, &shared));
        });
    }
    SettingsChanged(settings.clone())
        .emit(&app)
        .map_err(|e| e.to_string())?;
    Ok(settings)
}

#[tauri::command]
#[specta::specta]
fn get_appearance_env(state: tauri::State<'_, Arc<AppState>>) -> AppearanceEnv {
    state.env.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Started with no window: by an agent's bridge (`--background`, D-216), so working for an agent
/// never puts Beryl in front of the user, or for automated checks (`BERYL_BACKGROUND`). Opening
/// Beryl from the Start menu shows this same copy.
pub(crate) fn started_hidden() -> bool {
    std::env::var_os("BERYL_BACKGROUND").is_some() || std::env::args().any(|a| a == "--background")
}

/// Shows the main window once the UI has painted, so launch never flashes white.
/// When `BERYL_BACKGROUND` is set (automated background checks over CDP), the window stays hidden
/// and never steals focus.
#[tauri::command]
#[specta::specta]
fn ui_ready(window: WebviewWindow) -> Result<(), String> {
    if started_hidden() {
        return Ok(());
    }
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())
}

/// The window waits for the UI to paint (`ui_ready`), but never forever: a page that fails to
/// load or signal would leave Beryl running with no window, so after 3 s it shows
/// whatever it has.
fn show_if_never_ready(window: WebviewWindow) {
    if started_hidden() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        if !window.is_visible().unwrap_or(true) {
            tracing::warn!("the UI did not report ready within 3 s; showing the window anyway");
            let _ = window.show();
            let _ = window.set_focus();
        }
    });
}

/// While Beryl is away (unfocused for 30 s, or minimised) its WebView holds as little memory as
/// it can; focus brings it back to normal within 5 s (D-212). A plain check every 5 s: no focus
/// events to miss, and a window that never had focus is covered too.
fn memory_when_away(app: AppHandle) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        let mut away_since = std::time::Instant::now();
        let mut low = false;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(5));
            let Some(w) = app.get_webview_window("main") else { return };
            let focused = w.is_focused().unwrap_or(true);
            if focused {
                away_since = std::time::Instant::now();
            }
            // Hidden (opened for an agent) or minimised: low at once; unfocused: after 30 s.
            let hidden = !w.is_visible().unwrap_or(true) || w.is_minimized().unwrap_or(false);
            let want = !focused && (hidden || away_since.elapsed().as_secs() >= 30);
            if want != low {
                low = want;
                render::platform::set_memory_low(&w, low);
                tracing::info!(low, "WebView memory target");
            }
        }
    });
}

/// A launch by an agent's bridge (`--background`): it must never show the window.
#[cfg_attr(debug_assertions, allow(dead_code))] // the single-instance plugin is release-only
pub(crate) fn agent_launch(args: &[String]) -> bool {
    args.iter().any(|a| a == "--background")
}

/// Brings the main window to the front: restored if minimised, shown if hidden, focused. Only
/// for a person opening Beryl again; agents never bring it forward (D-232).
#[cfg_attr(debug_assertions, allow(dead_code))] // the single-instance plugin is release-only
pub(crate) fn bring_forward(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        // Windows only lets a background app take focus in some cases; a moment on top makes
        // sure the window is seen even when it may not take the keyboard.
        let _ = w.set_always_on_top(true);
        let _ = w.set_always_on_top(false);
        let _ = w.set_focus();
    }
}

/// Every skill an agent can read, bundled and from the library, for choosing the core ones
/// (Settings › Library, D-214).
#[tauri::command]
#[specta::specta]
fn design_skills() -> Vec<mcp::skills::DesignSkill> {
    mcp::skills::all_skills()
}

/// Project-scoped open-licence fonts stored under `<project>/assets/fonts/`.
#[tauri::command]
#[specta::specta]
fn project_fonts(
    ws: tauri::State<'_, Arc<documents::Workspace>>,
    project: String,
) -> Result<Vec<mcp::assets::ProjectFont>, String> {
    let dir = ws.with(&project, |p| Ok(std::path::PathBuf::from(p.info().path)))?;
    Ok(mcp::assets::list_project_fonts(&dir))
}

/// Resolves a `beryl-asset:` filename in `<project>/assets/` to a data URL for sandboxed frames.
#[tauri::command]
#[specta::specta]
fn project_asset_data(
    ws: tauri::State<'_, Arc<documents::Workspace>>,
    project: String,
    filename: String,
) -> Result<String, String> {
    let dir = ws.with(&project, |p| Ok(std::path::PathBuf::from(p.info().path)))?;
    mcp::assets::asset_data_url(&dir, &filename)
}

#[tauri::command]
#[specta::specta]
fn design_kits_list() -> Vec<mcp::kits::DesignKit> {
    mcp::kits::all_kits()
}

#[tauri::command]
#[specta::specta]
fn design_patterns_list() -> Vec<mcp::kits::DesignPatternMeta> {
    mcp::kits::all_pattern_metas()
}

#[tauri::command]
#[specta::specta]
fn design_pattern_html(
    id: String,
    theme: Option<String>,
) -> Result<mcp::kits::DesignPatternPayload, String> {
    mcp::kits::get_pattern(&id, theme.as_deref())
}

#[tauri::command]
#[specta::specta]
fn backgrounds_list(mood: Option<String>) -> Vec<mcp::assets::BackgroundItem> {
    mcp::assets::all_backgrounds(mood.as_deref())
}

#[tauri::command]
#[specta::specta]
async fn mirror_frame(
    app: AppHandle,
    mcp_state: tauri::State<'_, Arc<mcp::Mcp>>,
    project: String,
    page: String,
    frame: String,
) -> Result<mcp::mirror::MirrorInfo, String> {
    mcp_state
        .mirror
        .ensure_mirror(&app, project, page, frame)
        .await
}

/// Opens a loopback Beryl live-mirror URL in the default browser (refuses non-loopback URLs).
#[tauri::command]
#[specta::specta]
fn open_mirror_url(url: String) -> Result<(), String> {
    if !url.starts_with("http://127.0.0.1:") {
        return Err("only loopback Beryl mirror URLs can be opened".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("open browser: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("browser open is only implemented on Windows".into())
    }
}

/// Whether the window should be drawn dark, resolving `System` against the OS.
fn resolved_dark(settings: &Settings, env: &AppearanceEnv) -> bool {
    match settings.theme {
        ThemePref::Dark => true,
        ThemePref::Light => false,
        ThemePref::System => env.system_dark,
    }
}

/// Puts Mica behind the window in Glass (where allowed) and removes it in Solid.
fn apply_material(app: &AppHandle, state: &AppState) {
    let settings = state
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let env = state.env.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let glass = settings.material == Material::Glass && env.glass_allowed();
    let dark = resolved_dark(&settings, &env);
    let prev = {
        let mut applied = state.applied.lock().unwrap_or_else(|e| e.into_inner());
        if *applied == Some((glass, dark)) {
            return;
        }
        applied.replace((glass, dark))
    };
    // Only what changed (D-203): each of these is a DWM round trip that repaints the window.
    let theme_changed = prev.map(|p| p.1) != Some(dark);
    let was_glass = prev.is_some_and(|p| p.0);
    // Only the editor window wears the material; the hidden render window stays plain.
    for window in app
        .webview_windows()
        .values()
        .filter(|w| w.label() == "main")
    {
        #[cfg(windows)]
        {
            // Acrylic blurs whatever sits behind the window (D-061), the way Glint does; the
            // theme decides whether Windows draws it light or dark.
            if theme_changed {
                let _ = window.set_theme(Some(if dark {
                    tauri::Theme::Dark
                } else {
                    tauri::Theme::Light
                }));
            }
            if prev.is_none() {
                let _ = window_vibrancy::clear_mica(window);
            }
            // The window's own ground, after Ember: in Solid the window and its WebView start in
            // the theme's colour, so the first frame Windows shows is never the WebView's white.
            // Glass keeps them clear for the backdrop.
            if prev.is_none() || theme_changed || glass != was_glass {
                let ground = match (glass, dark) {
                    (true, _) => tauri::window::Color(0, 0, 0, 0),
                    (false, true) => tauri::window::Color(10, 10, 10, 255),
                    (false, false) => tauri::window::Color(245, 246, 247, 255),
                };
                let _ = window.set_background_color(Some(ground));
            }
            if !glass && !was_glass {
                continue;
            }
            let result = if glass {
                let tint = if dark {
                    (12, 12, 12, 140)
                } else {
                    (248, 248, 248, 198)
                };
                window_vibrancy::apply_acrylic(window, Some(tint))
            } else {
                window_vibrancy::clear_acrylic(window)
            };
            if let Err(err) = result {
                tracing::warn!(?err, "window material could not be changed");
            }
        }
        #[cfg(not(windows))]
        let _ = (window, glass, dark, theme_changed, was_glass);
    }
}

fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(tauri_specta::collect_commands![
            get_settings,
            update_settings,
            get_appearance_env,
            ui_ready,
            documents::project_default_dir,
            documents::project_create,
            documents::project_open,
            documents::project_close,
            documents::project_recent,
            documents::project_pages,
            documents::page_create,
            documents::page_rename,
            documents::page_delete,
            documents::frame_create,
            documents::frame_update,
            documents::frames_delete,
            documents::frames_move,
            devices::device_status_bar,
            documents::doc_apply_ops,
            documents::doc_html,
            documents::doc_tree,
            documents::doc_subscribe,
            documents::doc_unsubscribe,
            documents::doc_views_reset,
            render::render_html,
            export::export_frames,
            export::export_preview,
            export::export_reveal,
            import::import_images,
            import::import_image_data,
            import::import_webpage,
            import::import_captured_page,
            import::extension_folder,
            figma::import_design_file,
            figma::import_design_bytes,
            figma::import_figma_clipboard,
            figma::get_import_report,
            figma::apply_font_swaps,
            figma::copy_for_figma,
            documents::project_pin,
            documents::project_archive,
            documents::project_forget,
            backup::project_delete,
            backup::backup_list,
            backup::backup_create,
            backup::backup_restore,
            backup::backup_remove,
            backup::backup_clear_auto,
            backup::backup_reveal,
            backup::backup_pick_file,
            documents::project_folders,
            library::library_list,
            library::library_remove,
            library::library_update,
            library::fonts::library_fonts,
            library::fonts::library_font_to_project,
            documents::folder_create,
            documents::folder_rename,
            documents::folder_delete,
            documents::project_set_folder,
            documents::project_set_thumbnail,
            documents::project_pick_folder,
            documents::doc_undo,
            documents::doc_redo,
            documents::checkpoint_create,
            documents::checkpoint_list,
            documents::checkpoint_restore,
            documents::checkpoint_revert,
            documents::checkpoint_diff,
            documents::checkpoint_turn,
            documents::thread_list,
            documents::thread_load,
            documents::thread_save,
            documents::thread_delete,
            board::tasks_list,
            board::task_put,
            board::task_remove,
            board::task_retry,
            board::task_place,
            board::task_assign,
            board::task_reserve,
            design::design_system,
            design::token_put,
            design::motion_put,
            design::state_add,
            design::dials_remove,
            design::diagram_create,
            review::comment_list,
            review::comment_put,
            review::comment_remove,
            review::comment_answer,
            review::comment_markdown,
            review::checkpoint_revert_some,
            review::checkpoint_frame_html,
            repo::code_of,
            devserver::dev_status,
            devserver::dev_start,
            devserver::dev_stop,
            repo::repo_get,
            repo::repo_changes,
            repo::repo_undo,
            repo::repo_link,
            repo::repo_unlink,
            repo::repo_update,
            repo::repo_scan,
            repo::repo_import_tokens,
            design::state_show,
            design::motion_remove,
            design::token_remove,
            design::screens_set,
            design::mode_put,
            design::mode_remove,
            drafts::draft_list,
            drafts::draft_compare,
            drafts::draft_apply,
            drafts::draft_discard,
            design_repo::design_repo_status,
            design_repo::design_repo_save,
            design_repo::design_repo_compare,
            design_repo::design_repo_frame,
            design_repo::design_repo_page,
            design_repo::design_repo_picture,
            edits::find_text,
            edits::replace_text,
            edits::version_list,
            edits::version_add,
            edits::version_show,
            edits::scale_layers,
            mcp::agent_steer,
            speech::speech_model,
            speech::speech_fetch,
            data::data_pick_file,
            data::data_read,
            data::data_source,
            data::data_fill,
            live_files::live_files_status,
            live_files::live_files_set,
            live_files::live_files_choose,
            design::theme_copy,
            design::theme_paste,
            design::design_memory,
            design::brief_set,
            design::pin_put,
            design::memory_remove,
            design::decision_save,
            design::guide_put,
            design::rule_add,
            design::rule_set,
            design::rules_distill,
            design::component_create,
            design::component_put,
            design::component_remove,
            design::instance_create,
            design::instance_props,
            design::instance_reset,
            design::instance_detach,
            design::instance_swap,
            design::instance_capture,
            design::component_set_slot,
            design::instance_push_overrides,
            design::component_variant_matrix,
            design::component_code_sync,
            design::component_import_from_repo,
            design::library_publish,
            design::library_subscribe,
            design::library_updates,
            design::library_accept,
            taste::taste_extract_image,
            taste::taste_extract_site,
            taste::taste_extract_frame,
            taste::taste_extract_pixels,
            taste::taste_put,
            taste::taste_remove,
            taste::taste_activate,
            taste::taste_apply,
            taste::taste_board,
            taste::design_md_export,
            board::task_settle,
            board::claims_list,
            collab::room_state,
            collab::room_host_start,
            collab::room_invite_link,
            collab::room_set_peer_role,
            collab::room_set_allow_save_copy,
            collab::room_revoke_peer,
            collab::room_join,
            collab::room_leave,
            collab::room_save_copy,
            collab::room_discover_lan,
            collab::room_send_awareness,
            mcp::mcp_info,
            mcp::mcp_client_token,
            connect::connect_clients,
            connect::connect_client,
            connect::disconnect_client,
            connect::connect_install,
            updates::update_check,
            updates::update_install,
            mcp::mcp_focus,
            mcp::mcp_answer,
            mcp::render_set_assets,
            project_fonts,
            design_skills,
            project_asset_data,
            design_kits_list,
            design_patterns_list,
            design_pattern_html,
            backgrounds_list,
            mirror_frame,
            open_mirror_url,
            agents::agents_detect,
            agents::agents_models,
            harness::agent_send,
            harness::agent_prewarm,
            harness::agent_cancel,
            harness::agent_permission,
            harness::acp_support,
            harness::acp_install,
            harness::agent_sessions_status,
            harness::agent_sign_in,
        ])
        .events(tauri_specta::collect_events![
            SettingsChanged,
            AppearanceEnvChanged
        ])
}

/// Writes `src/bindings.ts`. Run by `cargo test` (and on every debug launch).
pub fn export_bindings(path: &str) {
    specta_builder()
        .export(
            specta_typescript::Typescript::default()
                .header("// SPDX-License-Identifier: AGPL-3.0-only\n// Generated by tauri-specta from src-tauri. Do not edit.\n"),
            path,
        )
        .expect("failed to export TypeScript bindings");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    // A copy with its own data folder (tests, previews) also gets its own WebView2 folder: sharing
    // the installed Beryl's let it restore that Beryl's tabs and run inside its browser process,
    // with that process's flags (D-212).
    if let Some(dir) = std::env::var_os("BERYL_DATA_DIR")
        && std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none()
    {
        // SAFETY: at start, before any other thread exists.
        unsafe { std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", std::path::Path::new(&dir).join("webview")) };
    }
    let builder = specta_builder();
    #[cfg(debug_assertions)]
    export_bindings("../src/bindings.ts");

    #[allow(unused_mut)] // only release builds add the single-instance plugin
    let mut app = tauri::Builder::default();
    // One Beryl at a time: a second launch (Start menu, taskbar, an agent's terminal) brings the
    // open window forward instead of starting a copy that fights the first over projects and the
    // MCP port. Not for test copies with their own data folder, nor `tauri dev` beside the
    // installed app.
    #[cfg(not(debug_assertions))]
    if std::env::var_os("BERYL_DATA_DIR").is_none() {
        app = app.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // An agent's bridge starting Beryl (`--background`) while it is already running, or
            // starting up for another agent, never shows the window.
            if !agent_launch(&args) {
                bring_forward(app);
            } else if let Some(mcp) = app.try_state::<std::sync::Arc<mcp::Mcp>>() {
                mcp.publish();
            }
        }));
    }
    app.register_asynchronous_uri_scheme_protocol(media::SCHEME, |ctx, req, done| {
        let (app, window) = (ctx.app_handle().clone(), ctx.webview_label().to_owned());
        tauri::async_runtime::spawn_blocking(move || done.respond(media::handle(&app, &window, &req)));
    })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            updates::check_early(app.handle());
            let custom_dir = std::env::var_os("BERYL_DATA_DIR").map(std::path::PathBuf::from);
            let dir = match &custom_dir {
                Some(d) => d.clone(),
                None => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&dir)?;
            let store = SettingsStore::open(&dir.join("app.db"))?;
            let settings = store.load()?;
            let state = Arc::new(AppState {
                store,
                settings: Mutex::new(settings),
                env: Mutex::new(appearance::probe()),
                applied: Mutex::new(None),
            });
            app.manage(state.clone());
            if let Some(main) = app.get_webview_window("main") {
                backdrop::keep_backdrop_active(&main);
                show_if_never_ready(main);
                memory_when_away(app.handle().clone());
            }
            let projects_dir = match &custom_dir {
                Some(d) => d.join("Projects"),
                None => app
                    .path()
                    .document_dir()
                    .map(|d| d.join("Beryl"))
                    .unwrap_or_else(|_| dir.join("Projects")),
            };
            let workspace = documents::Workspace::new(&dir.join("app.db"), projects_dir)?;
            workspace.set_auto_backup(state.settings.lock().unwrap_or_else(|e| e.into_inner()).auto_backup.days());
            app.manage(Arc::new(workspace));
            app.manage(Arc::new(collab::CollabManager::new(dir.join("rooms"))));
            let config_dir = match &custom_dir {
                Some(d) => d.clone(),
                None => app.path().app_config_dir().unwrap_or_else(|_| dir.clone()),
            };
            let library = Arc::new(library::Library::at(config_dir.join("library")));
            library::set_global(library.clone());
            app.manage(library);
            app.manage(Arc::new(live_files::LiveFiles::at(config_dir.join("design-files"))));
            live_files::start(app.handle());
            app.manage(Arc::new(mcp::Mcp::new(config_dir)));
            let manager = Arc::new(harness::AgentManager::new());
            manager.set_limit(state.settings.lock().unwrap_or_else(|e| e.into_inner()).agent_limit);
            app.manage(manager);
            mcp::start(app.handle());
            // Apps whose settings name Beryl keep working after an update (D-216).
            {
                let mcp = app.state::<Arc<mcp::Mcp>>().inner().clone();
                std::thread::spawn(move || connect::refresh(&mcp));
            }
            apply_material(app.handle(), &state);
            watch_environment(app.handle().clone(), state);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running Beryl")
        .run(|app, e| match e {
            // Closing the main window quits Beryl. Its hidden helper windows (agent screenshots,
            // page pulls, PDF export) used to keep the process running with no window, and the
            // Start menu then handed every launch to that invisible copy (D-212).
            tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } if label == "main" => {
                app.exit(0);
            }
            // Dev servers Beryl started end with it (D-169).
            tauri::RunEvent::Exit => devserver::stop_all(),
            _ => {}
        });
}

/// Re-probes the OS every two seconds; on a change, re-applies the material and tells the views.
fn watch_environment(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let next = appearance::probe();
            let changed = {
                let mut env = state.env.lock().unwrap_or_else(|e| e.into_inner());
                let changed = *env != next;
                *env = next.clone();
                changed
            };
            if changed {
                apply_material(&app, &state);
                if let Err(err) = AppearanceEnvChanged(next).emit(&app) {
                    tracing::warn!(?err, "could not send the appearance change");
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_theme_follows_the_os() {
        let mut env = appearance::probe();
        let s = Settings::default();
        env.system_dark = true;
        assert!(resolved_dark(&s, &env));
        env.system_dark = false;
        assert!(!resolved_dark(&s, &env));
    }

    /// An agent's bridge launching Beryl while it runs never shows the window (D-232).
    #[test]
    fn agent_launches_stay_in_the_background() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(agent_launch(&args(&["beryl.exe", "--background"])));
        assert!(!agent_launch(&args(&["beryl.exe"])));
        assert!(!agent_launch(&args(&["beryl.exe", "project.beryl"])));
    }

    /// Keeps `src/bindings.ts` in step with the Rust commands; CI fails if it changes.
    #[test]
    fn export_typescript_bindings() {
        export_bindings("../src/bindings.ts");
    }
}
