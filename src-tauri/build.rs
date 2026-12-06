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
    ];
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to build CFDeck permissions and app metadata");
}
