use serde::Deserialize;
use tauri::AppHandle;

use crate::core::error::Result;

#[derive(Clone, Copy, Deserialize)]
pub enum InterfaceLanguage {
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en")]
    English,
}

#[tauri::command]
pub fn native_locale(app: AppHandle, language: InterfaceLanguage) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        use crate::core::error::AppError;
        use tauri::Manager;
        let menu = app
            .try_state::<SettingsItem>()
            .ok_or_else(AppError::internal)?;
        menu.0
            .set_text(match language {
                InterfaceLanguage::Chinese => "设置…",
                InterfaceLanguage::English => "Settings…",
            })
            .map_err(|_| AppError::internal())?;
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    crate::native_desktop::update_language(&app, matches!(language, InterfaceLanguage::English))?;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = (app, language);
    Ok(())
}

#[cfg(target_os = "macos")]
struct SettingsItem(tauri::menu::MenuItem<tauri::Wry>);

#[cfg(target_os = "macos")]
pub fn install_menu(app: &mut tauri::App) -> tauri::Result<()> {
    use tauri::{
        Emitter, Manager,
        menu::{Menu, MenuItem, PredefinedMenuItem},
    };
    const ITEM: &str = "cfdeck-settings";
    let menu = Menu::default(app.handle())?;
    let settings = MenuItem::with_id(app, ITEM, "设置…", true, Some("Command+Comma"))?;
    let items = menu.items()?;
    if let Some(application_menu) = items.first().and_then(|item| item.as_submenu()) {
        // Tauri 的 macOS 菜单从应用子菜单起始，保留 About、Services 和 Quit 等系统项。
        let separator = PredefinedMenuItem::separator(app)?;
        application_menu.insert_items(&[&settings, &separator], 2)?;
    }
    app.set_menu(menu)?;
    app.manage(SettingsItem(settings));
    app.on_menu_event(|app, event| {
        if event.id() == ITEM
            && let Some(window) = app.get_webview_window("main")
        {
            let _ = window.show();
            let _ = window.set_focus();
            let _ = window.emit_to("main", "cfdeck-open-settings", ());
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn native_global_shortcut(app: AppHandle, enabled: bool) -> Result<()> {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        crate::native_desktop::change_shortcut(&app, enabled)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (app, enabled);
        Err(crate::core::error::AppError::new(
            "unsupported",
            "This action is available on desktop only.",
        ))
    }
}

#[tauri::command]
pub async fn native_clipboard_png(app: AppHandle) -> Result<tauri::ipc::Response> {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let png = tauri::async_runtime::spawn_blocking(move || {
            crate::native_desktop::clipboard_png(&app)
        })
        .await
        .map_err(|_| crate::core::error::AppError::internal())??;
        Ok(tauri::ipc::Response::new(png))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = app;
        Err(crate::core::error::AppError::new(
            "unsupported",
            "This action is available on desktop only.",
        ))
    }
}
