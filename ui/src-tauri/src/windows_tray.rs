use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};

const OPEN: &str = "tunnel-open";
const STOP: &str = "tunnel-stop";
const QUIT: &str = "tunnel-quit";

pub struct Tray {
    icon: TrayIcon<Wry>,
    status: MenuItem<Wry>,
    open: MenuItem<Wry>,
    stop: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

fn labels(state: &str, zh: bool) -> (&'static str, &'static str, bool) {
    match (state, zh) {
        ("CONNECTED", true) => ("已连接", "断开连接", true),
        ("CONNECTED", false) => ("Connected", "Disconnect", true),
        ("CONNECTING", true) => ("连接中", "取消连接", true),
        ("CONNECTING", false) => ("Connecting", "Cancel connection", true),
        (_, true) => ("未连接", "断开连接", false),
        (_, false) => ("Disconnected", "Disconnect", false),
    }
}

impl Tray {
    pub fn update(&self, app: &AppHandle, state: &str, zh: bool) -> tauri::Result<()> {
        let (status, stop, enabled) = labels(state, zh);
        let product = app.package_info().name.as_str();
        self.icon
            .set_tooltip(Some(format!("{product} · {status}")))?;
        self.status.set_text(status)?;
        self.open
            .set_text(if zh { "打开主窗口" } else { "Open window" })?;
        self.stop.set_text(stop)?;
        self.stop.set_enabled(enabled)?;
        self.quit.set_text(if zh { "退出" } else { "Quit" })?;
        Ok(())
    }
}

pub fn install(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let icon = tauri::include_image!("icons/32x32.png");
    let status = MenuItem::with_id(app, "tunnel-status", "未连接", false, None::<&str>)?;
    let open = MenuItem::with_id(app, OPEN, "打开主窗口", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, STOP, "断开连接", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "退出", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &status,
            &PredefinedMenuItem::separator(app)?,
            &open,
            &stop,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let icon = TrayIconBuilder::with_id("tunnel-link")
        .icon(icon)
        .tooltip(app.package_info().name.clone())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                super::show_main(tray.app_handle(), false);
            }
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            OPEN => super::show_main(app, false),
            QUIT => super::show_main(app, true),
            STOP => app.state::<super::Controller>().cancel(),
            _ => {}
        })
        .build(app)?;
    app.manage(Tray {
        icon,
        status,
        open,
        stop,
        quit,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_only_offers_stop_for_an_active_session() {
        for zh in [true, false] {
            assert!(!labels("DISCONNECTED", zh).2);
            assert!(!labels("UNKNOWN", zh).2);
            assert!(labels("CONNECTING", zh).2);
            assert!(labels("CONNECTED", zh).2);
            assert_ne!(labels("CONNECTING", zh).1, labels("CONNECTED", zh).1);
        }
    }
}
