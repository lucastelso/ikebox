//! Ikebox desktop app (Tauri v2).
//!
//! This layer is thin (ADR-0009): the commands convert between the UI's DTOs
//! ([`dto`]) and `ikebox-core`, where all the logic lives. The webview
//! only sees the commands registered here; there are no shell or fs plugins.

pub mod certificate_cmd;
pub mod commands;
pub mod component_cmd;
pub mod desktop;
pub mod dto;
pub mod editor_cmd;
pub mod profiles_cmd;
pub mod settings;
pub mod settings_cmd;
pub mod token_cmd;
pub mod update;

use tauri_specta::{Builder, ErrorHandlingMode, collect_commands, collect_events};

/// Registry of the commands and events exposed to the UI (the source of the
/// TypeScript bindings). Errors arrive typed
/// (`{ status: "error", error: UiError }`).
#[must_use]
pub fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .error_handling(ErrorHandlingMode::Result)
        .disable_serde_phases()
        .commands(collect_commands![
            commands::app_info,
            commands::run_diagnostics,
            commands::list_profiles,
            commands::credentials_status,
            commands::save_credentials,
            commands::connect,
            commands::disconnect,
            commands::status,
            commands::forget_credentials,
            certificate_cmd::choose_p12_file,
            certificate_cmd::import_client_certificate,
            token_cmd::choose_token_module,
            token_cmd::list_token_certificates,
            token_cmd::remember_token_certificate,
            commands::anonymize_log,
            commands::set_language,
            profiles_cmd::choose_import_file,
            profiles_cmd::confirm_import,
            profiles_cmd::profile_details,
            profiles_cmd::export_profile,
            profiles_cmd::delete_profile,
            editor_cmd::proposal_presets,
            editor_cmd::new_profile_draft,
            editor_cmd::edit_profile_draft,
            editor_cmd::check_profile_draft,
            editor_cmd::save_profile_draft,
            editor_cmd::ca_entries,
            editor_cmd::choose_ca_file,
            component_cmd::component_status,
            component_cmd::install_component,
            component_cmd::uninstall_component,
            settings_cmd::app_settings,
            settings_cmd::set_close_to_tray,
            settings_cmd::set_update_check,
            settings_cmd::open_release_page,
        ])
        .events(collect_events![
            dto::SessionUpdate,
            dto::ImportPreview,
            dto::StatusUpdate,
            dto::UpdateFound
        ])
}

/// Starts the app.
///
/// # Panics
/// If Tauri cannot start (e.g. no graphical display).
pub fn run() {
    // Before anything else, so the webview processes inherit it.
    if let Err(e) = ikebox_core::secrets::disable_core_dumps() {
        tracing::warn!("could not disable core dumps: {e}");
    }
    // Rust messages (tray, notifications, errors) follow the session locale
    // until the UI applies the user's choice (`set_language`).
    ikebox_core::i18n::set_lang(ikebox_core::i18n::Lang::from_env());
    // Up to 0.9 this was IPsec Client (ADR-0031): the configuration moves
    // before anything reads it; the keyring entries, which may need the
    // keyring unlocked, move in the background.
    if ikebox_core::legacy::move_config() {
        tracing::info!("moved the IPsec Client configuration to Ikebox");
    }
    std::thread::spawn(|| match ikebox_core::legacy::move_keyring() {
        Some(Ok(n)) => tracing::info!("moved {n} credential(s) from IPsec Client to Ikebox"),
        Some(Err(e)) => tracing::warn!("IPsec Client credentials not moved yet: {e}"),
        None => {}
    });
    let builder = specta_builder();
    #[allow(clippy::expect_used)] // startup failure: there is no way to go on
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::ConnectionLock::default())
        .manage(profiles_cmd::PendingImports::default())
        .manage(certificate_cmd::PendingP12::default())
        .manage(token_cmd::PendingModules::default())
        .manage(settings::SettingsState::default())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            if !desktop::acquire_single_instance(app.handle()) {
                // A window was already open: it was brought to the front.
                app.handle().exit(0);
                return Ok(());
            }
            builder.mount_events(app);
            desktop::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            desktop::handle_close(window, event);
            handle_drop(window, event);
        })
        .run(tauri::generate_context!())
        .expect("failed to start Ikebox");
}

/// A file dropped on the window: Rust reads it, builds the preview and tells
/// the UI (the webview never gets the path).
fn handle_drop(window: &tauri::Window, event: &tauri::WindowEvent) {
    use tauri::{DragDropEvent, Manager, WindowEvent};
    use tauri_specta::Event as _;
    let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event else {
        return;
    };
    let Some(path) = paths.first().cloned() else {
        return;
    };
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let pending = app.state::<profiles_cmd::PendingImports>();
        if let Ok(preview) = profiles_cmd::preview_path(&pending, path) {
            let _ = preview.emit(&app);
        }
    });
}

#[cfg(test)]
mod tests {
    use specta_typescript::Typescript;

    /// `src/bindings.ts` must be up to date with the Rust commands and types.
    /// To regenerate: `UPDATE_BINDINGS=1 cargo test -p ikebox-app bindings`.
    #[test]
    fn bindings_are_up_to_date() {
        let committed = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts");
        let tmp = tempfile::NamedTempFile::new().expect("tmp");
        super::specta_builder()
            .export(
                Typescript::default().header("// Generated by tauri-specta; do not edit.\n"),
                tmp.path(),
            )
            .expect("exportar bindings");
        let generated = std::fs::read_to_string(tmp.path()).expect("ler gerado");
        if std::env::var_os("UPDATE_BINDINGS").is_some() {
            std::fs::write(committed, &generated).expect("gravar bindings");
            return;
        }
        let current = std::fs::read_to_string(committed).unwrap_or_default();
        assert!(
            current == generated,
            "src/bindings.ts desatualizado: rode UPDATE_BINDINGS=1 cargo test -p ikebox-app bindings"
        );
    }
}
