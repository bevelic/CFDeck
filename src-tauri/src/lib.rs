mod commands;
mod core;
mod device_key;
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
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let builder = builder
        .plugin(native_desktop::shortcut_plugin())
        .plugin(tauri_plugin_clipboard_manager::init());
    #[cfg(target_os = "android")]
    let builder = builder
        .plugin(native_share::plugin())
        .plugin(tauri_plugin_fs::init());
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
            #[cfg(target_os = "macos")]
            {
                let app = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let mut clock = tokio::time::interval(std::time::Duration::from_secs(15));
                    loop {
                        clock.tick().await;
                        native_tray_drop::expire(&app);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::vault_status,
            commands::vault_initialize,
            commands::vault_migrate,
            commands::vault_migrate_keychain,
            commands::profile_list,
            commands::profile_create,
            commands::profile_remove,
            commands::profile_credential,
            commands::profile_proxy,
            commands::profile_probe,
            commands::cf_connect,
            commands::cf_scoped_token,
            commands::cf_zones,
            commands::cf_domain_search,
            commands::cf_record,
            commands::cf_dns,
            commands::cf_dns_search,
            commands::cf_dns_change,
            commands::cf_dns_export,
            commands::cf_dns_batch,
            commands::cf_dns_import_preview,
            commands::cf_dns_import,
            commands::cf_ssl,
            commands::cf_ssl_change,
            commands::cf_registrations,
            commands::cf_registration,
            commands::cf_redirect_lists,
            commands::cf_redirect_items,
            commands::cf_redirect_rules,
            commands::cf_redirect_change,
            commands::cf_redirect_status,
            commands::cf_email_routing,
            commands::cf_email_add_address,
            commands::cf_email_change,
            commands::resend_observe,
            commands::resend_message_status,
            commands::resend_change_schedule,
            commands::resend_send,
            commands::tailnet_devices,
            commands::tailnet_device,
            commands::tailnet_device_change,
            commands::tailnet_routes,
            commands::tailnet_exit,
            commands::cf_tunnels,
            commands::cf_tunnel_detail,
            commands::cf_tunnel_connector,
            commands::cf_reusable_access_policies,
            commands::cf_managed_access_app,
            commands::cf_managed_access_app_change,
            commands::cf_reusable_access_policy,
            commands::cf_reusable_access_policy_change,
            commands::cf_scoped_access_policy,
            commands::cf_scoped_access_policy_change,
            commands::cf_tunnel_dns_binding,
            commands::cf_tunnel_dns_binding_change,
            commands::cf_tunnel_disconnect,
            commands::cf_tunnel_deployment_token,
            commands::cf_tunnel_rotate_token,
            commands::cf_tunnel_delete_preview,
            commands::cf_tunnel_delete,
            commands::cf_tunnel_deleted,
            commands::cf_tunnel_create,
            commands::cf_tunnel_rename,
            commands::cf_tunnel_private_routes,
            commands::cf_tunnel_route_change,
            commands::cf_virtual_networks,
            commands::cf_virtual_network_change,
            commands::cf_tunnel_editable_ingress,
            commands::cf_tunnel_change_ingress,
            commands::cf_access_apps,
            commands::cf_access_policies,
            commands::cf_access_app_detail,
            commands::cf_access_policy_detail,
            commands::pangolin_sites,
            commands::pangolin_resources,
            commands::pangolin_domains,
            commands::pangolin_public_detail,
            commands::pangolin_public_change,
            commands::pangolin_private_resources,
            commands::cf_ai_neurons,
            commands::cf_ai_catalog,
            commands::cf_ai_embed,
            commands::cf_ai_transcribe,
            commands::cf_gateways,
            commands::cf_gateway_analytics,
            commands::cf_gateway_logs,
            commands::cf_gateway_routes,
            commands::cf_gateway_history,
            commands::cf_workers,
            commands::cf_worker_detail,
            commands::cf_worker_versions,
            commands::cf_worker_bindings,
            commands::cf_worker_rollback,
            commands::cf_worker_zone_routes,
            commands::cf_pages_projects,
            commands::cf_pages_detail,
            commands::cf_pages_retry,
            commands::cf_pages_domain_change,
            commands::cf_pages_rollback,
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
            commands::r2_buckets,
            commands::r2_bucket_change,
            commands::r2_cors,
            commands::r2_cors_change,
            commands::r2_domain_change,
            commands::r2_objects,
            commands::r2_object_info,
            commands::r2_download,
            commands::r2_put,
            commands::r2_delete,
            commands::r2_copy,
            commands::r2_begin,
            commands::r2_part,
            commands::r2_complete,
            commands::r2_verify,
            commands::r2_abort,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run CFDeck");
}
