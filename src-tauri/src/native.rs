use serde::Deserialize;
use tauri::AppHandle;

use crate::core::error::{AppError, Result};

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
pub(crate) async fn save_artifact(
    app: AppHandle,
    file_name: String,
    mut source: impl std::io::Read + Send + 'static,
    io_error: fn() -> AppError,
) -> Result<bool> {
    use tauri_plugin_dialog::{DialogExt, FilePath};
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_file_name(file_name)
        .save_file(move |destination| {
            let _ = sender.send(destination);
        });
    let Some(destination) = receiver.await.map_err(|_| io_error())? else {
        return Ok(false);
    };
    tauri::async_runtime::spawn_blocking(move || {
        match destination {
            FilePath::Path(path) => {
                let parent = path.parent().ok_or_else(io_error)?;
                let mut copy = tempfile::NamedTempFile::new_in(parent).map_err(|_| io_error())?;
                std::io::copy(&mut source, &mut copy).map_err(|_| io_error())?;
                copy.as_file().sync_all().map_err(|_| io_error())?;
                copy.persist(path).map_err(|_| io_error())?;
            }
            #[cfg(target_os = "android")]
            FilePath::Url(uri) if uri.scheme() == "content" => {
                use std::io::Write;
                use tauri_plugin_fs::{FsExt, OpenOptions};
                let mut options = OpenOptions::new();
                options.write(true).truncate(true);
                let mut document = app
                    .fs()
                    .open(FilePath::Url(uri), options)
                    .map_err(|_| io_error())?;
                std::io::copy(&mut source, &mut document).map_err(|_| io_error())?;
                document.flush().map_err(|_| io_error())?;
            }
            _ => return Err(io_error()),
        }
        Ok(true)
    })
    .await
    .map_err(|_| io_error())?
}
