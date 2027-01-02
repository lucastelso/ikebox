//! Commands exposed to the UI. Thin: they delegate to `ikebox-core`.
//!
//! All of them are `async` (synchronous Tauri commands run on the UI thread),
//! and blocking operations (disk, keyring over D-Bus) go to `spawn_blocking`.

use ikebox_core::profiles::{CredentialKind, Profile, ProfileStore};
use ikebox_core::secrets::{
    AskEveryTime, AskStore, ClientCertificate, Credentials, KeyringStore, SecretStore, TokenRef,
    describe_pem, mask,
};
use ikebox_core::session::{self, ConnectOptions};
use ikebox_core::{tr, trf};
use secrecy::{ExposeSecret, SecretString};
use tauri::AppHandle;
use tauri_specta::Event as _;
use tokio::sync::Mutex;

use crate::dto::{
    AppInfo, BrokenProfile, ClientCertSummary, Connection, CredentialField, CredentialsInput,
    CredentialsStatus, DiagnosticCheck, ProfileList, ProfileSummary, SessionUpdate, UiError,
    UiErrorKind,
};

/// Prevents two connection operations at the same time (e.g. a double click).
#[derive(Debug, Default)]
pub struct ConnectionLock(pub(crate) Mutex<()>);

/// Runs blocking work off the runtime's threads.
pub(crate) async fn blocking<T, F>(f: F) -> Result<T, UiError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, UiError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| {
        UiError::new(
            UiErrorKind::Other,
            trf!("Internal failure: {e}", "Falha interna: {e}"),
        )
    })?
}

fn store() -> Result<ProfileStore, UiError> {
    Ok(ProfileStore::new(ProfileStore::default_dir()?))
}

fn load_profile(id: &str) -> Result<Profile, UiError> {
    Ok(store()?.load(id)?)
}

/// App and engine version.
#[tauri::command]
#[specta::specta]
#[must_use]
pub fn app_info() -> AppInfo {
    AppInfo {
        version: ikebox_core::VERSION.to_owned(),
        engine_image: engine_label(),
    }
}

/// What the System footer shows after "engine": the Docker image in
/// development builds, "embedded" in release builds (no Docker engine).
fn engine_label() -> String {
    #[cfg(feature = "docker")]
    return ikebox_core::engine::context::image_tag();
    #[cfg(not(feature = "docker"))]
    return tr!("embedded", "embutido").to_owned();
}

/// Environment diagnostics (the same as `ikebox-cli doctor`).
#[tauri::command]
#[specta::specta]
pub async fn run_diagnostics() -> Vec<DiagnosticCheck> {
    ikebox_core::diagnostics::doctor()
        .await
        .iter()
        .map(DiagnosticCheck::from)
        .collect()
}

/// Available profiles.
#[tauri::command]
#[specta::specta]
pub async fn list_profiles() -> Result<ProfileList, UiError> {
    blocking(|| {
        let list = store()?.list()?;
        Ok(ProfileList {
            profiles: list.profiles.iter().map(ProfileSummary::from).collect(),
            broken: list
                .broken
                .into_iter()
                .map(|(path, error)| BrokenProfile {
                    file: path
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    error,
                })
                .collect(),
        })
    })
    .await
}

/// What the profile requires and what is already stored (without revealing
/// values).
#[tauri::command]
#[specta::specta]
pub async fn credentials_status(profile_id: String) -> Result<CredentialsStatus, UiError> {
    blocking(move || {
        let profile = load_profile(&profile_id)?;
        let ask = AskStore::open_default()?.load(&profile)?;
        let keyring = KeyringStore::new().ok();
        status_of(
            &profile,
            keyring.as_ref().map(|k| k as &dyn SecretStore),
            &ask,
        )
    })
    .await
}

fn status_of(
    profile: &Profile,
    keyring: Option<&dyn SecretStore>,
    ask: &AskEveryTime,
) -> Result<CredentialsStatus, UiError> {
    let mut required: Vec<CredentialField> = profile
        .required_credentials()
        .into_iter()
        .map(CredentialField::from)
        .collect();
    if profile.auth.uses_token() {
        // The certificate is read from the token: there is no file to ask for.
        required.retain(|field| *field != CredentialField::ClientCertificate);
    }
    required.dedup();
    let mut stored = Vec::new();
    let mut masked_user = None;
    let mut client_certificate = None;
    if let Some(store) = keyring {
        // A one-time password (otp) and what the person chose to type every
        // time are never stored: always asked.
        for kind in &ask.storable(profile) {
            if !kind.is_typed() {
                continue;
            }
            if let Some(value) = store.get(&profile.id, *kind)? {
                if !kind.is_secret() {
                    masked_user = Some(mask(value.expose_secret()));
                }
                stored.push(CredentialField::from(*kind));
            }
        }
        // The certificate counts as stored only with its key (or the
        // reference to the key on the token), and usable.
        let get = |kind| store.get(&profile.id, kind);
        if profile.auth.uses_token() {
            if let (Some(cert), Some(key)) = (
                get(CredentialKind::ClientCert)?,
                get(CredentialKind::TokenKey)?,
            ) && let Ok(info) = describe_pem(cert.expose_secret())
                && TokenRef::from_json(key.expose_secret()).is_ok()
            {
                client_certificate = Some(ClientCertSummary::from(&info));
                stored.push(CredentialField::TokenCertificate);
            }
        } else if profile.auth.uses_client_certificate()
            && let (Some(cert), Some(key)) = (
                get(CredentialKind::ClientCert)?,
                get(CredentialKind::ClientKey)?,
            )
            && let Ok(pair) = ClientCertificate::from_pem(cert.expose_secret(), key.expose_secret())
        {
            client_certificate = Some(ClientCertSummary::from(pair.info()));
            stored.push(CredentialField::ClientCertificate);
        }
    }
    Ok(CredentialsStatus {
        required,
        stored,
        ask_every_time: ask
            .kinds()
            .iter()
            .copied()
            .map(CredentialField::from)
            .collect(),
        masked_user,
        keyring_available: keyring.is_some(),
        client_certificate,
    })
}

/// Edits the profile's credentials without connecting (ADR-0034): stores the
/// typed ones now (an empty field keeps what is stored) and sets which are
/// asked at every connection, which leave the keyring at once.
///
/// Not while connecting: a connection that remembers stores, at its end, what
/// it read at its start, and would undo this.
#[tauri::command]
#[specta::specta]
pub async fn save_credentials(
    lock: tauri::State<'_, ConnectionLock>,
    profile_id: String,
    credentials: CredentialsInput,
    ask_every_time: Vec<CredentialField>,
) -> Result<(), UiError> {
    let Ok(_guard) = lock.0.try_lock() else {
        return Err(UiError::new(
            UiErrorKind::Busy,
            tr!(
                "Wait for the current operation to finish.",
                "Aguarde a operação em andamento terminar."
            ),
        ));
    };
    blocking(move || {
        let profile = load_profile(&profile_id)?;
        let keyring = KeyringStore::new().ok();
        store_edited(
            &profile,
            keyring.as_ref().map(|k| k as &dyn SecretStore),
            &AskStore::open_default()?,
            credentials,
            &ask_every_time,
        )
    })
    .await
}

fn store_edited(
    profile: &Profile,
    keyring: Option<&dyn SecretStore>,
    ask_store: &AskStore,
    input: CredentialsInput,
    ask_every_time: &[CredentialField],
) -> Result<(), UiError> {
    let kinds: Vec<CredentialKind> = ask_every_time
        .iter()
        .filter_map(|f| f.typed_kind())
        .collect();
    let ask = AskEveryTime::of(profile, &kinds);
    // Only what was typed: what is stored is not read, and stays.
    let mut typed = Credentials::new();
    apply_input(&mut typed, input);
    let to_store = ask
        .storable(profile)
        .into_iter()
        .any(|kind| typed.get(kind).is_some());
    if to_store && keyring.is_none() {
        return Err(UiError::new(
            UiErrorKind::Keyring,
            tr!(
                "The system keyring is not available: there is nowhere safe to store the credentials.",
                "O chaveiro do sistema não está disponível: não há onde guardar as credenciais com segurança."
            ),
        ));
    }
    // The choice first: if the keyring fails next, what is asked every time
    // is already ignored in it.
    ask_store.save(profile, &ask)?;
    if let Some(keyring) = keyring {
        typed.save(keyring, profile, &ask)?;
    }
    Ok(())
}

/// Connects the profile. The typed credentials complete (or replace) the
/// stored ones; with `remember`, they go to the keyring. Progress arrives
/// through the [`SessionUpdate`] event.
#[tauri::command]
#[specta::specta]
pub async fn connect(
    app: AppHandle,
    lock: tauri::State<'_, ConnectionLock>,
    profile_id: String,
    credentials: CredentialsInput,
    remember: bool,
) -> Result<Connection, UiError> {
    let Ok(_guard) = lock.0.try_lock() else {
        return Err(UiError::new(
            UiErrorKind::Busy,
            tr!(
                "A connection is already in progress.",
                "Já há uma conexão em andamento."
            ),
        ));
    };

    let (profile, creds, store, ask) = blocking(move || {
        let profile = load_profile(&profile_id)?;
        let keyring = KeyringStore::new().ok();
        let ask = AskStore::open_default()?.load(&profile)?;
        let mut creds = match &keyring {
            Some(store) => Credentials::load(store, &profile, &ask)?,
            None => Credentials::new(),
        };
        apply_input(&mut creds, credentials);
        let missing = creds.missing(&profile);
        if !missing.is_empty() {
            return Err(UiError {
                kind: UiErrorKind::MissingCredentials,
                message: tr!(
                    "Enter the missing credentials.",
                    "Informe as credenciais que faltam."
                )
                .to_owned(),
                details: missing
                    .iter()
                    .map(|k| ikebox_core::secrets::describe(*k).to_owned())
                    .collect(),
            });
        }
        // Stored only after the connection succeeds (audit P2): a mistyped
        // password must not end up in the keyring. Without a keyring, fail
        // now, before connecting.
        if remember && keyring.is_none() {
            return Err(UiError::new(
                UiErrorKind::Keyring,
                tr!(
                    "The system keyring is not available; uncheck \"remember\".",
                    "O chaveiro do sistema não está disponível; desmarque \"lembrar\"."
                ),
            ));
        }
        Ok((profile, creds, keyring.filter(|_| remember), ask))
    })
    .await?;

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let emitter = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(event) = rx.recv().await {
            let _ = SessionUpdate::from(event).emit(&emitter);
        }
    });

    let (info, stored) = session::connect_then_remember(
        &profile,
        &creds,
        &ConnectOptions::default(),
        Some(tx),
        store.as_ref().map(|s| (s as &dyn SecretStore, &ask)),
    )
    .await?;
    if matches!(stored, Some(Err(_))) {
        // The VPN is up: a keyring failure is a notice, not an error.
        crate::desktop::notify(
            tr!("Credentials not stored", "Credenciais não guardadas"),
            tr!(
                "Connected, but the system keyring refused the credentials: they will be asked again next time.",
                "Conectado, mas o chaveiro do sistema recusou as credenciais: elas serão pedidas de novo na próxima vez."
            ),
        );
    }
    Ok(Connection::from(&info))
}

/// Completes the credentials with what was typed (empty fields are ignored).
fn apply_input(creds: &mut Credentials, input: CredentialsInput) {
    use ikebox_core::profiles::CredentialKind as K;
    for (kind, value) in [
        (K::Psk, input.psk),
        (K::XauthUser, input.xauth_user),
        (K::XauthPassword, input.xauth_password),
        (K::EapIdentity, input.eap_identity),
        (K::EapPassword, input.eap_password),
        (K::TokenPin, input.token_pin),
    ] {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            creds.set(kind, SecretString::from(value));
        }
    }
}

/// Disconnects (tells the gateway and tears the engine down).
#[tauri::command]
#[specta::specta]
pub async fn disconnect() -> Result<bool, UiError> {
    Ok(session::disconnect().await?)
}

/// Active connection, if any (it works even if the CLI opened it).
#[tauri::command]
#[specta::specta]
pub async fn status() -> Result<Option<Connection>, UiError> {
    Ok(session::status().await?.as_ref().map(Connection::from))
}

/// Deletes the profile's stored credentials.
#[tauri::command]
#[specta::specta]
pub async fn forget_credentials(profile_id: String) -> Result<(), UiError> {
    blocking(move || {
        let profile = load_profile(&profile_id)?;
        Credentials::forget(&KeyringStore::new()?, &profile)?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use ikebox_core::profiles::CredentialKind;

    #[test]
    fn a_token_profile_asks_for_the_token_not_for_a_file() {
        use ikebox_core::profiles::parse_profile;
        use ikebox_core::secrets::MemoryStore;
        let mut profile =
            parse_profile(include_str!("../../presets/example-ikev2-eap.json")).expect("preset");
        profile.auth.local[0].method = ikebox_core::profiles::LocalMethod::Certificate;
        profile.auth.local[0].token = true;
        let keyring = MemoryStore::new();
        let status =
            || status_of(&profile, Some(&keyring), &AskEveryTime::nothing()).expect("status");
        assert_eq!(
            status().required,
            [CredentialField::TokenCertificate, CredentialField::TokenPin]
        );
        assert!(status().stored.is_empty());

        // Chosen once (token_cmd): only the PIN is asked from then on.
        let cert = include_str!("../../crates/core/tests/fixtures/ca/rsa-leaf.pem");
        for (kind, value) in [
            (CredentialKind::ClientCert, cert),
            (
                CredentialKind::TokenKey,
                r#"{"module":"/usr/lib64/pkcs11/example.so","id":"01"}"#,
            ),
        ] {
            keyring
                .set(&profile.id, kind, &SecretString::from(value))
                .expect("set");
        }
        assert_eq!(status().stored, [CredentialField::TokenCertificate]);
        assert!(status().client_certificate.is_some(), "its expiry is shown");
    }

    #[test]
    fn editing_changes_only_what_was_typed_or_chosen() {
        use ikebox_core::profiles::parse_profile;
        use ikebox_core::secrets::MemoryStore;
        let profile = parse_profile(include_str!(
            "../../presets/example-ikev1-aggressive-xauth.json"
        ))
        .expect("preset");
        let dir = tempfile::tempdir().expect("tempdir");
        let ask_store = AskStore::new(dir.path().join("ask-every-time.json"));
        let keyring = MemoryStore::new();
        let stored = |kind| {
            keyring
                .get(&profile.id, kind)
                .expect("get")
                .map(|v| v.expose_secret().to_owned())
        };
        let input = |psk: &str, user: &str, password: &str| CredentialsInput {
            psk: Some(psk.into()),
            xauth_user: Some(user.into()),
            xauth_password: Some(password.into()),
            ..Default::default()
        };
        let edit = |input, ask: &[CredentialField]| {
            store_edited(&profile, Some(&keyring), &ask_store, input, ask)
        };

        edit(input("psk-falsa", "usuario.exemplo", "antiga"), &[]).expect("all");
        edit(input("", "", "nova"), &[]).expect("only the password");
        assert_eq!(stored(CredentialKind::Psk).as_deref(), Some("psk-falsa"));
        assert_eq!(
            stored(CredentialKind::XauthUser).as_deref(),
            Some("usuario.exemplo")
        );
        assert_eq!(
            stored(CredentialKind::XauthPassword).as_deref(),
            Some("nova")
        );

        // Chosen to be asked: it leaves the keyring, even if typed now.
        edit(input("", "", "outra"), &[CredentialField::XauthPassword]).expect("ask");
        assert_eq!(stored(CredentialKind::XauthPassword), None);
        assert_eq!(stored(CredentialKind::Psk).as_deref(), Some("psk-falsa"));
        let ask = ask_store.load(&profile).expect("load");
        assert_eq!(ask.kinds(), [CredentialKind::XauthPassword]);

        // Without a keyring the choice can be made, but nothing is stored.
        let without =
            |input, ask: &[CredentialField]| store_edited(&profile, None, &ask_store, input, ask);
        without(input("", "", ""), &[CredentialField::Psk]).expect("choice only");
        let err = without(input("", "", "nova"), &[]).expect_err("nowhere to store");
        assert_eq!(err.kind, UiErrorKind::Keyring);
        let ask = ask_store.load(&profile).expect("load");
        assert_eq!(ask.kinds(), [CredentialKind::Psk], "unchanged by the error");
    }

    #[test]
    fn input_fills_only_given_fields() {
        let mut creds = Credentials::new();
        creds.set(CredentialKind::Psk, SecretString::from("guardada"));
        apply_input(
            &mut creds,
            CredentialsInput {
                psk: Some(String::new()),
                xauth_user: Some("usuario".into()),
                xauth_password: None,
                eap_identity: None,
                eap_password: None,
                token_pin: Some("1234".into()),
            },
        );
        let psk = creds.get(CredentialKind::Psk).expect("psk");
        assert_eq!(psk.expose_secret(), "guardada", "vazio não substitui");
        assert_eq!(creds.xauth_user(), Some("usuario"));
        assert!(creds.get(CredentialKind::XauthPassword).is_none());
        assert!(
            creds.get(CredentialKind::TokenPin).is_some(),
            "the token PIN goes through"
        );
    }
}

/// Log ready to copy or attach to a bug report: besides the identities, the
/// gateway, the profile's DNS servers and domains and every IP address become
/// placeholders (`<gateway>`, `<ip-1>`, `<domain-1>`). Text copied in the app
/// always goes through here.
#[tauri::command]
#[specta::specta]
pub async fn anonymize_log(profile_id: String, lines: Vec<String>) -> Result<String, UiError> {
    blocking(move || {
        let profile = load_profile(&profile_id)?;
        // No need to open the keyring (it could ask for a password just to
        // copy): the anonymizer masks identities by the shape of the charon
        // line, so the XAuth username is masked even when this process never
        // saw the credentials.
        let anonymizer = session::anonymizer_for(&profile, None);
        Ok(anonymizer.anonymize(&lines.join("\n")))
    })
    .await
}

/// Language of the messages built in Rust (errors, tray, notifications):
/// `"en"` or `"pt"`. The UI calls it at startup and when the user changes the
/// language.
#[tauri::command]
#[specta::specta]
pub fn set_language(lang: String) {
    use ikebox_core::i18n::{Lang, set_lang};
    set_lang(if lang == "pt" { Lang::Pt } else { Lang::En });
}
