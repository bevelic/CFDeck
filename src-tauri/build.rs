fn main() {
    const COMMANDS: &[&str] = &[
        "vault_status",
        "vault_unlock",
        "vault_lock",
        "profile_list",
        "profile_create",
        "profile_remove",
        "profile_credential",
        "profile_proxy",
        "profile_probe",
        "cf_zones",
        "cf_dns",
        "cf_dns_change",
        "cf_ssl",
        "cf_registrations",
        "cf_redirect_lists",
        "cf_redirect_items",
        "cf_redirect_rules",
        "cf_redirect_change",
        "cf_redirect_status",
        "native_locale",
        "r2_objects",
        "r2_put",
        "r2_delete",
        "r2_begin",
        "r2_part",
        "r2_complete",
        "r2_verify",
        "r2_abort",
    ];
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to build CFDeck permissions and app metadata");
}
