mod activity_hooks;
pub mod aggregate;
pub mod claude_install;
pub mod commands;
#[cfg(target_os = "macos")]
mod dashboard_placement;
pub mod db;
mod desktop_token;
pub mod discovery;
pub mod model;
pub mod parsers;
pub mod pricing;
pub mod quota;
mod remote;
mod snapshot;
pub mod startup;
#[cfg(target_os = "macos")]
mod widget_cursor;
mod widget_state;

use std::sync::atomic::{AtomicU8, Ordering};
use tauri::image::Image;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use tauri::menu::HELP_SUBMENU_ID;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::watch;

pub(crate) struct UpdateSchedule(watch::Sender<discovery::UpdateCheckInterval>);
pub(crate) struct NavigationRequested(AtomicU8);
pub(crate) struct WidgetMenuItem(MenuItem<tauri::Wry>);

#[tauri::command]
fn take_navigation_request(state: tauri::State<'_, NavigationRequested>) -> Option<&'static str> {
    match state.0.swap(0, Ordering::SeqCst) {
        1 => Some("dashboard"),
        2 => Some("settings"),
        _ => None,
    }
}

fn start_update_schedule(app: &mut tauri::App, interval: discovery::UpdateCheckInterval) {
    let (sender, mut receiver) = watch::channel(interval);
    app.manage(UpdateSchedule(sender));
    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let interval = *receiver.borrow_and_update();
            let Some(duration) = interval.duration() else {
                if receiver.changed().await.is_err() {
                    break;
                }
                continue;
            };
            tokio::select! {
                changed = receiver.changed() => {
                    if changed.is_err() { break; }
                }
                _ = tokio::time::sleep(duration) => {
                    if let Ok(updater) = handle.updater_builder().timeout(std::time::Duration::from_secs(15)).build() {
                        tokio::select! {
                            changed = receiver.changed() => {
                                if changed.is_err() { break; }
                            }
                            result = updater.check() => {
                                if matches!(result, Ok(Some(_))) {
                                    if let Some(window) = handle.get_webview_window("main") {
                                        let _ = window.emit("periodic-update-available", ());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    });
}

pub(crate) fn apply_background_mode(app: &tauri::AppHandle, enabled: bool) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(if enabled {
        tauri::ActivationPolicy::Accessory
    } else {
        tauri::ActivationPolicy::Regular
    })?;
    #[cfg(not(target_os = "macos"))]
    let _ = (app, enabled);
    Ok(())
}

fn setup_app_menu(app: &tauri::AppHandle) -> tauri::Result<()> {
    let menu = Menu::default(app)?;
    let check_updates = MenuItem::with_id(
        app,
        "check-for-updates",
        "Check for Updates…",
        true,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(app, "open-settings", "Settings…", true, Some("CmdOrCtrl+,"))?;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let settings_menu = menu.items()?.into_iter().next();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let settings_menu = menu.get(HELP_SUBMENU_ID);
    if let Some(submenu) = settings_menu.and_then(|item| item.as_submenu().cloned()) {
        submenu.insert(&check_updates, 1)?;
        submenu.insert(&settings, 2)?;
    }
    app.set_menu(menu)?;
    Ok(())
}

fn setup_tray(app: &tauri::AppHandle, background: bool) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Dashboard", true, None::<&str>)?;
    let widget = MenuItem::with_id(
        app,
        "toggle-widget",
        "Toggle widget",
        background,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(app, "open-settings", "Settings…", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &widget, &settings, &separator, &quit])?;
    // Token-chips mark: 36x36 template mask (18 pt at 2x). Alpha carries the faded chips.
    let tray_icon = Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;
    TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(true)
        .icon(tray_icon)
        .icon_as_template(true)
        .build(app)?;
    app.manage(WidgetMenuItem(widget));
    Ok(())
}

fn show_dashboard(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(target_os = "macos")]
        let restore_placement = !window.is_visible().unwrap_or(false);
        let _ = apply_background_mode(app, false);
        #[cfg(target_os = "macos")]
        if restore_placement {
            dashboard_placement::restore(&window);
        }
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn open_dashboard(app: tauri::AppHandle) {
    handle_menu(&app, "open");
}

fn handle_menu(app: &tauri::AppHandle, id: &str) {
    match id {
        "open" => {
            app.state::<NavigationRequested>()
                .0
                .store(1, Ordering::SeqCst);
            show_dashboard(app);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.emit("navigation-requested", ());
            }
        }
        "open-settings" => {
            app.state::<NavigationRequested>()
                .0
                .store(2, Ordering::SeqCst);
            show_dashboard(app);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.emit("navigation-requested", ());
            }
        }
        "check-for-updates" => {
            show_dashboard(app);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.emit("check-for-updates", ());
            }
        }
        "toggle-widget" => {
            let background = app
                .path()
                .app_config_dir()
                .ok()
                .map(|dir| discovery::load_settings(&dir).background_mode)
                .unwrap_or(false);
            if !background {
                return;
            }
            if let Some(window) = app.get_webview_window("widget") {
                if window.is_visible().unwrap_or(false) {
                    if window.hide().is_ok() {
                        widget_state::set_visible(app, false);
                    }
                } else {
                    widget_state::ensure_placed(&window);
                    if window.show().is_ok() {
                        widget_state::set_visible(app, true);
                        let _ = app.emit_to("widget", "widget-shown", ());
                        widget_state::emit_mode(app);
                    }
                }
            }
        }
        "quit" => {
            widget_state::capture(app);
            app.exit(0);
        }
        _ => {}
    }
}

#[cfg(target_os = "macos")]
fn widget_collection_behavior(
    current: objc2_app_kit::NSWindowCollectionBehavior,
    joins_all_applications: bool,
) -> objc2_app_kit::NSWindowCollectionBehavior {
    use objc2_app_kit::NSWindowCollectionBehavior as Behavior;

    let mut behavior = current
        & !(Behavior::MoveToActiveSpace
            | Behavior::FullScreenPrimary
            | Behavior::FullScreenNone
            | Behavior::Primary
            | Behavior::Auxiliary
            | Behavior::CanJoinAllApplications);
    behavior |= Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary;
    if joins_all_applications {
        behavior |= Behavior::CanJoinAllApplications;
    }
    behavior
}

#[cfg(all(test, target_os = "macos"))]
mod widget_window_tests {
    use super::widget_collection_behavior;
    use objc2_app_kit::NSWindowCollectionBehavior as Behavior;

    #[test]
    fn collection_behavior_supports_old_and_new_macos() {
        let current = Behavior::MoveToActiveSpace
            | Behavior::FullScreenPrimary
            | Behavior::FullScreenNone
            | Behavior::Primary
            | Behavior::Auxiliary
            | Behavior::IgnoresCycle;
        let expected =
            Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary | Behavior::IgnoresCycle;

        assert_eq!(widget_collection_behavior(current, false), expected);
        assert_eq!(
            widget_collection_behavior(current, true),
            expected | Behavior::CanJoinAllApplications
        );
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            app.manage(quota::Refresh::default());
            app.manage(quota::AntigravityQuotaState::default());
            activity_hooks::refresh_owned();
            remote::initialize(app.handle());
            app.manage(NavigationRequested(AtomicU8::new(0)));
            let settings = discovery::load_settings(&app.path().app_config_dir()?);
            start_update_schedule(app, settings.update_check_interval);
            #[cfg(target_os = "macos")]
            apply_background_mode(app.handle(), true)?;
            #[cfg(not(target_os = "macos"))]
            if let Some(window) = app.get_webview_window("main") {
                window.set_title(&format!("Token Tracker v{}", commands::version_label()))?;
                window.show()?;
            }
            let cache_dir = app.path().app_cache_dir()?;
            let db_path = app.path().app_data_dir()?.join("token-tracker.sqlite");
            let (store, db_warning) = startup::open_store_with_recovery(&db_path);
            app.manage(commands::AppState::new(
                pricing::PriceTable::load(&cache_dir),
                store,
                db_warning,
            ));
            let widget = WebviewWindowBuilder::new(
                app,
                "widget",
                WebviewUrl::App("index.html?view=widget".into()),
            )
            .title("Token Tracker Widget")
            .inner_size(194.0, 100.0)
            .transparent(true)
            .visible(false)
            .accept_first_mouse(true)
            .decorations(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true);
            // Windows draws a rectangular DWM shadow around undecorated windows, visible behind the rounded card.
            #[cfg(windows)]
            let widget = widget.shadow(false);
            let widget = widget.build()?;
            #[cfg(target_os = "macos")]
            {
                use objc2_app_kit::NSWindow;
                use objc2_foundation::{NSOperatingSystemVersion, NSProcessInfo};

                // setup runs on the main thread and the window owns this NSWindow.
                let native_window = unsafe { &*widget.ns_window()?.cast::<NSWindow>() };
                let supported = NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(
                    NSOperatingSystemVersion {
                        majorVersion: 13,
                        minorVersion: 0,
                        patchVersion: 0,
                    },
                );
                native_window.setCollectionBehavior(widget_collection_behavior(
                    native_window.collectionBehavior(),
                    supported,
                ));
            }
            #[cfg(target_os = "macos")]
            {
                // A widget created as an accessory can follow the active display
                // into fullscreen Spaces after the dashboard is shown.
                apply_background_mode(app.handle(), false)?;
                if let Some(window) = app.get_webview_window("main") {
                    window.set_title(&format!("Token Tracker v{}", commands::version_label()))?;
                    dashboard_placement::restore(&window);
                    window.show()?;
                }
            }
            widget_state::initialize(app.handle(), &widget, settings.background_mode)?;
            setup_app_menu(app.handle())?;
            setup_tray(app.handle(), settings.background_mode)?;
            Ok(())
        })
        .on_menu_event(|app, event| handle_menu(app, event.id().as_ref()))
        .on_window_event(|window, event| {
            if window.label() == "widget" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if window.hide().is_ok() {
                        widget_state::set_visible(window.app_handle(), false);
                    }
                }
            }
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let app = window.app_handle();
                    #[cfg(target_os = "macos")]
                    dashboard_placement::capture(app);
                    let background = app
                        .path()
                        .app_config_dir()
                        .ok()
                        .map(|dir| discovery::load_settings(&dir).background_mode)
                        .unwrap_or(false);
                    if background {
                        api.prevent_close();
                        if window.hide().is_ok() {
                            let _ = apply_background_mode(app, true);
                        }
                    } else {
                        widget_state::capture(app);
                        app.exit(0);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_sessions,
            commands::get_session,
            commands::get_sessions_detail,
            commands::save_csv,
            commands::pick_directory,
            commands::get_settings,
            take_navigation_request,
            commands::save_settings,
            commands::refresh_pricing,
            commands::relaunch_after_update,
            commands::get_db_warning,
            commands::get_version_label,
            quota::get_quota_windows,
            remote::remote_display,
            remote::ignored_activities,
            activity_hooks::activity_hooks,
            quota::refresh_antigravity_quota,
            quota::refresh_quota_auth,
            claude_install::get_claude_install,
            open_dashboard,
            widget_state::widget_layout,
            widget_state::widget_dock_drag,
            widget_state::widget_dock_end,
            widget_state::widget_mode,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, _event| {
            if matches!(_event, tauri::RunEvent::ExitRequested { .. }) {
                #[cfg(target_os = "macos")]
                dashboard_placement::capture(_app);
                widget_state::capture(_app);
            }
            #[cfg(target_os = "macos")]
            if matches!(_event, tauri::RunEvent::Reopen { .. }) {
                show_dashboard(_app);
            }
        });
}
