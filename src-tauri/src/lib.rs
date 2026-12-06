mod commands;
mod core;
mod native;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod native_desktop;
#[cfg(target_os = "android")]
mod native_share;
#[cfg(target_os = "macos")]
mod native_tray_drop;
mod providers;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let builder = builder
        .plugin(native_desktop::shortcut_plugin())
        .plugin(tauri_plugin_clipboard_manager::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(native_share::plugin());
    builder
        .setup(|app| {
            #[cfg(target_os = "macos")]
            native::install_menu(app)?;
            let folder = app.path().app_local_data_dir()?.join("vault");
            app.manage(core::vault::Vault::new(folder));
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            if let Err(error) = native_desktop::install_tray(app) {
                eprintln!("CFDeck tray could not be created: {error}");
            }
            let app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut clock = tokio::time::interval(std::time::Duration::from_secs(15));
                loop {
                    clock.tick().await;
                    #[cfg(target_os = "macos")]
                    native_tray_drop::expire(&app);
                    // status 淘汰过期会话而不续期；后台留有密钥的时间不超过一个检查周期。
                    let status = app.state::<core::vault::Vault>().status();
                    #[cfg(any(target_os = "macos", target_os = "windows"))]
                    native_desktop::vault_status(&app, status.is_ok_and(|status| status.unlocked));
                    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                    let _ = status;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::vault_status,
            commands::vault_unlock,
            commands::vault_lock,
            commands::profile_list,
            commands::profile_create,
            commands::profile_remove,
            commands::profile_credential,
            commands::profile_proxy,
            commands::profile_probe,
            commands::cf_zones,
            commands::cf_domain_search,
            commands::cf_record,
            commands::cf_dns,
            commands::cf_dns_change,
            commands::cf_ssl,
            commands::cf_registrations,
            commands::cf_redirect_lists,
            commands::cf_redirect_items,
            commands::cf_redirect_rules,
            commands::cf_redirect_change,
            commands::cf_redirect_status,
            commands::cf_email_routing,
            commands::cf_email_change,
            commands::resend_observe,
            commands::resend_send,
            commands::tailnet_devices,
            commands::tailnet_routes,
            commands::tailnet_exit,
            commands::cf_tunnels,
            commands::cf_tunnel_detail,
            commands::cf_access_apps,
            commands::cf_access_policies,
            commands::pangolin_sites,
            commands::pangolin_resources,
            commands::cf_ai_neurons,
            commands::cf_ai_embed,
            commands::cf_ai_transcribe,
            commands::cf_gateways,
            commands::cf_gateway_analytics,
            commands::cf_gateway_logs,
            commands::cf_gateway_routes,
            commands::cf_workers,
            commands::cf_worker_detail,
            commands::cf_pages_projects,
            commands::cf_pages_detail,
            commands::cf_pages_retry,
            native::native_locale,
            native::native_global_shortcut,
            native::native_clipboard_png,
            #[cfg(target_os = "macos")]
            native_tray_drop::native_tray_drop_info,
            #[cfg(target_os = "macos")]
            native_tray_drop::native_tray_drop_read,
            #[cfg(target_os = "android")]
            native_share::native_share_list,
            #[cfg(target_os = "android")]
            native_share::native_share_read,
            #[cfg(target_os = "android")]
            native_share::native_share_discard,
            #[cfg(target_os = "android")]
            native_share::native_haptic,
            #[cfg(target_os = "android")]
            native_share::native_local_network,
            commands::r2_storage_snapshot,
            commands::r2_domains,
            commands::r2_domain_change,
            commands::r2_objects,
            commands::r2_put,
            commands::r2_delete,
            commands::r2_begin,
            commands::r2_part,
            commands::r2_complete,
            commands::r2_verify,
            commands::r2_abort,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run CFDeck");
}
