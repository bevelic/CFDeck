use tauri::{
    AppHandle, Emitter, Manager,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::core::error::{AppError, Result};

const SHORTCUT: &str = "CommandOrControl+K";
const TRAY: &str = "cfdeck-tray";
const OVERVIEW: &str = "cfdeck-tray-overview";
const PALETTE: &str = "cfdeck-tray-palette";
const SETTINGS: &str = "cfdeck-tray-settings";
const QUIT: &str = "cfdeck-tray-quit";

pub struct TrayMenu {
    status: MenuItem<tauri::Wry>,
    overview: MenuItem<tauri::Wry>,
    palette: MenuItem<tauri::Wry>,
    settings: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
    language: std::sync::atomic::AtomicBool,
    status_label: std::sync::atomic::AtomicU8,
}

pub fn shortcut_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _, event| {
            if event.state == ShortcutState::Pressed {
                bring_forward(app, "cfdeck-open-palette");
            }
        })
        .build()
}

pub(super) fn bring_forward(app: &AppHandle, event: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.emit_to("main", event, ());
    }
}

pub fn change_shortcut(app: &AppHandle, enabled: bool) -> Result<()> {
    let handler = app.global_shortcut();
    if enabled == handler.is_registered(SHORTCUT) {
        return Ok(());
    }
    let result = if enabled {
        handler.register(SHORTCUT)
    } else {
        handler.unregister(SHORTCUT)
    };
    result.map_err(|_| {
        AppError::new(
            "shortcut",
            "The system shortcut is unavailable. The window shortcut still works.",
        )
    })
}

pub fn install_tray(app: &tauri::App) -> tauri::Result<()> {
    let status = MenuItem::with_id(
        app,
        "cfdeck-tray-status",
        "凭证库：未解锁",
        false,
        None::<&str>,
    )?;
    let overview = MenuItem::with_id(app, OVERVIEW, "打开概览", true, None::<&str>)?;
    let palette = MenuItem::with_id(app, PALETTE, "打开命令面板", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, SETTINGS, "设置…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "退出 CFDeck", true, None::<&str>)?;
    let divider = PredefinedMenuItem::separator(app)?;
    let quit_divider = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &status,
            &divider,
            &overview,
            &palette,
            &settings,
            &quit_divider,
            &quit,
        ],
    )?;
    let builder = TrayIconBuilder::with_id(TRAY)
        .tooltip("CFDeck")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            OVERVIEW => bring_forward(app, "cfdeck-open-overview"),
            PALETTE => bring_forward(app, "cfdeck-open-palette"),
            SETTINGS => bring_forward(app, "cfdeck-open-settings"),
            QUIT => app.exit(0),
            _ => {}
        });
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(tray_glyph());
    #[cfg(target_os = "windows")]
    let builder = if let Some(icon) = app.default_window_icon() {
        builder.icon(icon.clone())
    } else {
        builder
    };
    let _tray = builder.build(app)?;
    #[cfg(target_os = "macos")]
    crate::native_tray_drop::install(app, &_tray);
    app.manage(TrayMenu {
        status,
        overview,
        palette,
        settings,
        quit,
        language: std::sync::atomic::AtomicBool::new(false),
        status_label: std::sync::atomic::AtomicU8::new(0),
    });
    Ok(())
}

#[cfg(target_os = "macos")]
fn tray_glyph() -> tauri::image::Image<'static> {
    // 20 px 模板图标使用 alpha 轮廓，以适应系统菜单栏明暗主题。
    let mut rgba = vec![0; 20 * 20 * 4];
    for y in 0_i32..20 {
        for x in 0_i32..20 {
            let middle = (x - 10).pow(2) + (y - 8).pow(2) <= 22;
            let left = (x - 5).pow(2) + (y - 12).pow(2) <= 12;
            let right = (x - 15).pow(2) + (y - 12).pow(2) <= 13;
            if (middle || left || right || (5..=15).contains(&x) && (11..=15).contains(&y))
                && !(y == 13 && (7..=13).contains(&x))
            {
                rgba[((y * 20 + x) * 4 + 3) as usize] = 255;
            }
        }
    }
    tauri::image::Image::new_owned(rgba, 20, 20)
}

pub fn update_language(app: &AppHandle, english: bool) -> Result<()> {
    use std::sync::atomic::Ordering;
    let Some(tray) = app.try_state::<TrayMenu>() else {
        return Ok(());
    };
    tray.language.store(english, Ordering::Relaxed);
    for (item, a, b) in [
        (&tray.overview, "Open overview", "打开概览"),
        (&tray.palette, "Open command palette", "打开命令面板"),
        (&tray.settings, "Settings…", "设置…"),
        (&tray.quit, "Quit CFDeck", "退出 CFDeck"),
    ] {
        item.set_text(if english { a } else { b })
            .map_err(|_| AppError::internal())?;
    }
    let unlocked = app
        .try_state::<crate::core::vault::Vault>()
        .is_some_and(|vault| vault.status().is_ok_and(|status| status.unlocked));
    vault_status(app, unlocked);
    Ok(())
}

pub fn vault_status(app: &AppHandle, unlocked: bool) {
    use std::sync::atomic::Ordering;
    if let Some(tray) = app.try_state::<TrayMenu>() {
        let english = tray.language.load(Ordering::Relaxed);
        let label = 1 + u8::from(english) * 2 + u8::from(unlocked);
        if tray.status_label.swap(label, Ordering::Relaxed) == label {
            return;
        }
        let message = match (english, unlocked) {
            (true, true) => "Credential vault: unlocked",
            (true, false) => "Credential vault: locked",
            (false, true) => "凭证库：已解锁",
            (false, false) => "凭证库：未解锁",
        };
        let _ = tray.status.set_text(message);
    }
}

pub fn clipboard_png(app: &AppHandle) -> Result<Vec<u8>> {
    let image = app
        .clipboard()
        .read_image()
        .map_err(|_| AppError::new("clipboard", "There is no readable image on the clipboard."))?;
    let pixels = u64::from(image.width()) * u64::from(image.height());
    if pixels == 0 || pixels > 8_000_000 || pixels * 4 != image.rgba().len() as u64 {
        return Err(AppError::new(
            "validation",
            "The clipboard image is too large.",
        ));
    }
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, image.width(), image.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(image.rgba()))
        .map_err(|_| AppError::internal())?;
    if data.len() > 16 * 1024 * 1024 {
        return Err(AppError::new(
            "validation",
            "The clipboard image is too large.",
        ));
    }
    Ok(data)
}
