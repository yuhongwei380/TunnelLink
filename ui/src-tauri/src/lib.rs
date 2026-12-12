#[cfg(any(tl_builtin, test))]
mod config_crypto;
mod credentials;
mod log_privacy;
#[cfg(test)]
mod privacy_settings;
mod profile_import;
mod profiles;
mod routing;
#[cfg(any(target_os = "macos", windows, test))]
mod uninstall;
mod vpn;
#[cfg(windows)]
mod windows_process;
#[cfg(windows)]
mod windows_startup;
#[cfg(windows)]
mod windows_tray;
pub mod worker;

#[cfg(target_os = "macos")]
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "macos", windows))]
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, Manager};
use vpn::Controller;

struct ExitApproval(AtomicBool);

#[tauri::command]
fn vpn_routing_preview(policy: routing::Policy, target: String) -> Result<String, String> {
    let matcher = policy.matcher(None)?;
    let target = target.trim();
    if target.is_empty() || target.len() > 253 || target.contains(char::is_whitespace) {
        return Err("Invalid target".into());
    }
    let exit = if let Ok(ip) = target.parse() {
        matcher.address(ip)
    } else {
        matcher.domain(target)
    };
    Ok(match exit {
        Some(routing::Exit::Vpn) => "vpn",
        Some(routing::Exit::Direct) => "direct",
        None => "original",
    }
    .into())
}

#[cfg(test)]
#[test]
fn routing_preview_matches_manual_regions_and_unconfigured_auto() {
    use routing::{Location, Mode, Policy};
    let mut policy = Policy {
        mode: Mode::Smart,
        location: Location::Auto,
        ..Policy::default()
    };
    assert!(vpn_routing_preview(policy.clone(), "baidu.com".into()).is_err());
    for (location, domestic, foreign) in [
        (Location::China, "direct", "vpn"),
        (Location::Overseas, "direct", "direct"),
    ] {
        policy.location = location;
        for (target, expected) in [
            ("www.baidu.com", domestic),
            ("1.2.4.1", domestic),
            ("example.org", foreign),
            ("8.8.8.8", foreign),
        ] {
            let exit = vpn_routing_preview(policy.clone(), target.into()).unwrap();
            assert_eq!(exit, expected, "{location:?} {target}");
        }
    }
    policy.force_vpn = vec![
        "DOMAIN-SUFFIX,corp.cn".into(),
        "IP-CIDR,192.168.7.0/24".into(),
    ];
    for location in [Location::China, Location::Overseas] {
        policy.location = location;
        for target in ["git.corp.cn", "192.168.7.2"] {
            assert_eq!(
                vpn_routing_preview(policy.clone(), target.into()).unwrap(),
                "vpn"
            );
        }
    }
}

#[tauri::command]
fn vpn_routing_policy(
    id: String,
    revision: String,
    policy: Option<routing::Policy>,
    state: tauri::State<'_, Controller>,
) -> Result<routing::Policy, String> {
    state.routing_policy(&id, &revision, policy)
}

#[tauri::command]
fn vpn_list_profiles(state: tauri::State<'_, Controller>) -> Result<serde_json::Value, String> {
    state.list_profiles()
}

#[tauri::command]
async fn vpn_import_profile(
    state: tauri::State<'_, Controller>,
) -> Result<serde_json::Value, String> {
    let controller = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match profiles::import_dialog()? {
        Some((name, parsed)) => controller.import_profile(&name, parsed),
        None => controller.list_profiles(),
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn vpn_select_profile(
    id: String,
    state: tauri::State<'_, Controller>,
) -> Result<serde_json::Value, String> {
    let controller = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || controller.change_profile("select", &id, ""))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn vpn_rename_profile(
    id: String,
    name: String,
    state: tauri::State<'_, Controller>,
) -> Result<serde_json::Value, String> {
    let controller = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || controller.change_profile("rename", &id, &name))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn vpn_delete_profile(
    id: String,
    state: tauri::State<'_, Controller>,
) -> Result<serde_json::Value, String> {
    let controller = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || controller.change_profile("delete", &id, ""))
        .await
        .map_err(|e| e.to_string())?
}

/// Runs before GUI/single-instance initialization, including from an uninstaller.
pub fn clear_saved_credentials() -> Result<(), String> {
    let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json"))
        .map_err(|error| error.to_string())?;
    let service = config["identifier"]
        .as_str()
        .ok_or("Missing application identifier")?;
    credentials::clear(service)
}

/// Runs from the Windows uninstaller after the GUI has exited.
#[cfg(windows)]
pub fn clear_uninstall_data() -> Result<(), String> {
    let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json"))
        .map_err(|error| error.to_string())?;
    let identifier = config["identifier"]
        .as_str()
        .ok_or("Missing application identifier")?;
    let mut errors = Vec::new();
    if let Err(error) = credentials::clear(identifier) {
        errors.push(error);
    }
    if let Err(error) = uninstall::remove_windows_app_data(identifier) {
        errors.push(format!("Unable to remove application data: {error}"));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

#[cfg(target_os = "macos")]
pub fn finish_uninstall(parent_pid: u32) -> i32 {
    let result = serde_json::from_str::<serde_json::Value>(include_str!("../tauri.conf.json"))
        .map_err(|e| e.to_string())
        .and_then(|config| {
            uninstall::finish(
                parent_pid,
                config["identifier"]
                    .as_str()
                    .ok_or("Missing application identifier")?,
            )
        });
    if let Err(error) = result {
        let _ = Command::new("/usr/bin/osascript")
            .args(["-e", "on run argv\ndisplay alert \"Tunnel Link 卸载未完成 / Uninstall incomplete\" message (item 1 of argv) as warning\nend run"])
            .arg(error).status();
        return 1;
    }
    0
}

#[tauri::command]
async fn app_uninstall(
    app: tauri::AppHandle,
    state: tauri::State<'_, Controller>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        use std::process::Stdio;
        let bundle = macos_app_bundle(&app).ok_or("Unable to locate the application bundle")?;
        if !macos_app_is_installed(&bundle) {
            return Err("Uninstall is only available for an installed application.".into());
        }
        let controller = state.inner().clone();
        tauri::async_runtime::spawn_blocking(move || {
            controller.prepare_uninstall()?;
            let result = (|| -> Result<(), String> {
                let mut child =
                    worker::command(std::env::current_exe().map_err(|e| e.to_string())?)
                        .args(["--finish-uninstall", &std::process::id().to_string()])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .map_err(|e| e.to_string())?;
                let mut commit = child
                    .stdin
                    .take()
                    .ok_or("Unable to prepare uninstall cleanup")?;
                if let Err(error) = uninstall::trash_bundle(&bundle) {
                    drop(commit);
                    let _ = child.wait();
                    return Err(error);
                }
                commit
                    .write_all(b"uninstall\n")
                    .map_err(|e| e.to_string())?;
                drop(commit);
                app.state::<ExitApproval>().0.store(true, Ordering::SeqCst);
                app.exit(0);
                Ok(())
            })();
            if result.is_err() {
                controller.cancel_uninstall();
            }
            result
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(windows)]
    {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let uninstaller = executable
            .parent()
            .ok_or("Unable to locate the application directory")?
            .join("uninstall.exe");
        if !uninstaller.is_file() {
            return Err("Uninstall is only available for an installed application.".into());
        }
        let controller = state.inner().clone();
        controller.prepare_uninstall()?;
        let result = Command::new(&uninstaller)
            .args(["/S", "/FROMAPP=1"])
            .spawn()
            .map_err(|error| format!("Unable to start the Windows uninstaller: {error}"));
        if result.is_err() {
            controller.cancel_uninstall();
            return result.map(|_| ());
        }
        app.state::<ExitApproval>().0.store(true, Ordering::SeqCst);
        app.exit(0);
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (app, state);
        Err("Use the system uninstaller on this platform.".into())
    }
}

#[tauri::command]
async fn vpn_connect(
    options: vpn::ConnectOptions,
    state: tauri::State<'_, Controller>,
) -> Result<serde_json::Value, String> {
    let controller = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || controller.connect(options))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn vpn_disconnect(state: tauri::State<'_, Controller>) -> Result<serde_json::Value, String> {
    let controller = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || controller.disconnect())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn vpn_status(state: tauri::State<'_, Controller>) -> serde_json::Value {
    state.status()
}
#[tauri::command]
fn vpn_get_logs(state: tauri::State<'_, Controller>) -> serde_json::Value {
    state.logs()
}
#[tauri::command]
fn vpn_clear_logs(state: tauri::State<'_, Controller>) -> serde_json::Value {
    state.clear_logs()
}

fn write_log_export(
    directory: &std::path::Path,
    stem: &str,
    contents: &str,
) -> Result<(std::path::PathBuf, String), String> {
    use std::io::Write;
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    for suffix in 0..1000 {
        let filename = if suffix == 0 {
            format!("{stem}.log")
        } else {
            format!("{stem}-{suffix}.log")
        };
        let path = directory.join(&filename);
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("Unable to create log export: {error}")),
        };
        if let Err(error) = file
            .write_all(contents.as_bytes())
            .and_then(|_| file.sync_all())
        {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(format!("Unable to write log export: {error}"));
        }
        return Ok((path, filename));
    }
    Err("Unable to choose a unique log export filename.".into())
}

#[tauri::command]
fn vpn_export_logs(
    app: tauri::AppHandle,
    range_minutes: u32,
    state: tauri::State<'_, Controller>,
) -> Result<serde_json::Value, String> {
    let now = chrono::Utc::now();
    let (contents, count) = state.export_logs(range_minutes, now)?;
    if count == 0 {
        return Err("No logs are available in the selected time range.".into());
    }
    let directory = app
        .path()
        .download_dir()
        .map_err(|error| error.to_string())?;
    let timestamp = now.format("%Y%m%d-%H%M%S");
    let stem = format!("TunnelLink-logs-{timestamp}-{range_minutes}m");
    let (path, filename) = write_log_export(&directory, &stem, &contents)?;
    Ok(serde_json::json!({
        "ok": true,
        "path": path.to_string_lossy(),
        "fileName": filename,
        "count": count
    }))
}
#[tauri::command]
async fn vpn_get_saved_credentials(
    state: tauri::State<'_, Controller>,
) -> Result<serde_json::Value, String> {
    let controller = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || controller.credentials())
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn app_get_meta(app: tauri::AppHandle) -> serde_json::Value {
    serde_json::json!({ "name": app.package_info().name, "version": app.package_info().version.to_string(), "platform": std::env::consts::OS })
}

#[cfg(target_os = "macos")]
fn macos_app_bundle(app: &tauri::AppHandle) -> Option<PathBuf> {
    // Tauri's resource directory is stable even when macOS launches an app
    // through a disk-image mount or an app-translocation path. Fall back to
    // current_exe for development builds that do not have a resource bundle.
    if let Ok(resources) = app.path().resource_dir() {
        if let Some(contents) = resources.parent() {
            if contents.file_name().is_some_and(|name| name == "Contents") {
                if let Some(bundle) = contents.parent() {
                    if bundle
                        .extension()
                        .is_some_and(|extension| extension == "app")
                    {
                        return Some(bundle.to_path_buf());
                    }
                }
            }
        }
    }
    let executable = std::env::current_exe().ok()?;
    executable
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .map(Path::to_path_buf)
}

#[cfg(target_os = "macos")]
fn macos_app_is_installed(bundle: &Path) -> bool {
    if bundle.parent() == Some(Path::new("/Applications")) {
        return true;
    }
    match (std::env::var_os("HOME"), bundle.parent()) {
        (Some(home), Some(parent)) => PathBuf::from(home).join("Applications") == parent,
        _ => false,
    }
}

#[tauri::command]
fn app_get_installation_state(app: tauri::AppHandle) -> serde_json::Value {
    #[cfg(target_os = "macos")]
    {
        let needs_install = macos_app_bundle(&app)
            .map(|bundle| !macos_app_is_installed(&bundle))
            .unwrap_or(false);
        return serde_json::json!({ "needsInstall": needs_install, "platform": "macos" });
    }
    #[cfg(not(target_os = "macos"))]
    {
        #[cfg(windows)]
        let can_uninstall = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|parent| parent.join("uninstall.exe")))
            .is_some_and(|path| path.is_file());
        #[cfg(not(windows))]
        let can_uninstall = false;
        let _ = app;
        serde_json::json!({ "needsInstall": false, "canUninstall": can_uninstall, "platform": std::env::consts::OS })
    }
}

#[tauri::command]
fn app_install_to_applications(
    app: tauri::AppHandle,
    approval: tauri::State<'_, ExitApproval>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let bundle = macos_app_bundle(&app).ok_or_else(|| {
            "Unable to locate the application bundle. Open the app from a macOS .app package."
                .to_string()
        })?;
        let name = bundle
            .file_name()
            .ok_or_else(|| "Unable to determine the application name.".to_string())?;
        let target = Path::new("/Applications").join(name);
        let copy = Command::new("/usr/bin/ditto")
            .arg("--rsrc")
            .arg("--extattr")
            .arg(&bundle)
            .arg(&target)
            .status()
            .map_err(|error| format!("Unable to copy the app: {error}"))?;
        if !copy.success() {
            return Err("macOS did not allow copying the app to Applications.".to_string());
        }
        let open = Command::new("/usr/bin/open")
            .arg(&target)
            .status()
            .map_err(|error| format!("Unable to reopen the copied app: {error}"))?;
        if !open.success() {
            return Err("The copied app could not be opened from Applications.".to_string());
        }
        approval.0.store(true, Ordering::SeqCst);
        app.exit(0);
        return Ok(());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, approval);
        Err("Moving the app to Applications is only available on macOS.".to_string())
    }
}

#[tauri::command]
fn app_get_ui_copy(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    const DEFAULT_UI_COPY: &[u8] = include_bytes!("../../../resources/settings/ui-copy.json");
    let directory = app
        .path()
        .app_config_dir()
        .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let path = directory.join("ui-copy.json");
    if !path.exists() {
        std::fs::write(&path, DEFAULT_UI_COPY).map_err(|error| error.to_string())?;
    }
    let contents = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&contents).map_err(|error| error.to_string())
}

#[tauri::command]
fn app_exit(
    app: tauri::AppHandle,
    state: tauri::State<'_, Controller>,
    approval: tauri::State<'_, ExitApproval>,
) {
    state.cancel();
    approval.0.store(true, Ordering::SeqCst);
    app.exit(0);
}

fn show_main(app: &tauri::AppHandle, request_exit: bool) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        if request_exit {
            let _ = window.emit("app-close-requested", ());
        }
    }
}

#[tauri::command]
fn app_update_tray(app: tauri::AppHandle, locale: String) -> Result<(), String> {
    #[cfg(windows)]
    if let Some(tray) = app.try_state::<windows_tray::Tray>() {
        let status = app.state::<Controller>().status();
        tray.update(
            &app,
            status["state"].as_str().unwrap_or_default(),
            locale == "zh",
        )
        .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    let _ = (app, locale);
    Ok(())
}

pub fn run() {
    #[cfg(windows)]
    if !windows_startup::ready() {
        return;
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app, false);
        }))
        .setup(|app| {
            let controller = Controller::new(app.config().identifier.clone());
            controller.initialize_profiles(app.path().app_data_dir()?.join("profiles"))?;
            app.manage(controller);
            app.manage(ExitApproval(AtomicBool::new(false)));
            #[cfg(windows)]
            if let Err(error) = windows_tray::install(app.handle()) {
                eprintln!("System tray unavailable: {error}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            vpn_connect,
            vpn_list_profiles,
            vpn_routing_policy,
            vpn_routing_preview,
            vpn_import_profile,
            vpn_select_profile,
            vpn_rename_profile,
            vpn_delete_profile,
            vpn_disconnect,
            vpn_status,
            vpn_get_logs,
            vpn_clear_logs,
            vpn_export_logs,
            vpn_get_saved_credentials,
            app_get_meta,
            app_get_installation_state,
            app_install_to_applications,
            app_uninstall,
            app_get_ui_copy,
            app_update_tray,
            app_exit
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                #[cfg(windows)]
                if window.label() == "main"
                    && window.try_state::<windows_tray::Tray>().is_some()
                    && window.hide().is_ok()
                {
                    return;
                }
                let _ = window.emit("app-close-requested", ());
            }
        })
        .build(tauri::generate_context!())
        .expect("Unable to initialize desktop client");
    app.run(|handle, event| match event {
        tauri::RunEvent::ExitRequested { api, .. } => {
            if !handle
                .state::<ExitApproval>()
                .0
                .swap(false, Ordering::SeqCst)
            {
                api.prevent_exit();
                show_main(handle, true);
            }
        }
        tauri::RunEvent::Exit => {
            handle.state::<Controller>().disconnect();
        }
        _ => {}
    });
}

#[cfg(test)]
mod app_tests {
    #[test]
    fn log_exports_are_log_files_and_do_not_overwrite_existing_exports() {
        let directory = tempfile::tempdir().unwrap();
        let (first_path, first_name) =
            super::write_log_export(directory.path(), "TunnelLink-logs-test-5m", "first\n")
                .unwrap();
        let (second_path, second_name) =
            super::write_log_export(directory.path(), "TunnelLink-logs-test-5m", "second\n")
                .unwrap();
        assert_eq!(first_name, "TunnelLink-logs-test-5m.log");
        assert_eq!(second_name, "TunnelLink-logs-test-5m-1.log");
        assert_eq!(std::fs::read_to_string(first_path).unwrap(), "first\n");
        assert_eq!(std::fs::read_to_string(second_path).unwrap(), "second\n");
    }
}
