//! Secrets and credentials (ADR-0007).
//!
//! - [`Credentials`]: a session's PSK, XAuth username and password, in memory
//!   zeroed on drop, with a redacted `Debug`;
//! - [`SecretStore`]: where to remember the credentials ([`KeyringStore`] =
//!   the system keyring, [`MemoryStore`] = memory only);
//! - [`AskEveryTime`]: what the person chose to type at every connection,
//!   never read from or written to the keyring (ADR-0034);
//! - [`Redactor`]/[`mask`]: masking identities in displayed logs.

mod ask;
mod client_cert;
mod credentials;
mod redact;
mod store;
pub(crate) mod token;

pub use ask::{AskEveryTime, AskStore};
pub use client_cert::{ClientCertInfo, ClientCertificate, MAX_PKCS12_BYTES, describe_pem};
pub use credentials::Credentials;
pub use redact::{Anonymizer, Redactor, mask, printable};
pub use store::{KEYRING_SERVICE, KeyringStore, MemoryStore, SecretStore, keyring_key};
pub use token::{
    AgentPublicKey, TokenCertificate, TokenError, TokenRef, TokenSigner, default_module,
    list_certificates,
};

use crate::profiles::CredentialKind;

/// Makes sure a crash of this process never writes its memory to disk.
///
/// While connecting, the process holds the PSK and the password. A core dump
/// (kept by `systemd-coredump` for days, readable by the user) would put them
/// on disk, which ADR-0007 forbids. The limit is inherited by child
/// processes, so it also covers the webview, where the password is typed.
///
/// # Errors
/// The `setrlimit` error (lowering a limit is always allowed, so this is not
/// expected).
pub fn disable_core_dumps() -> std::io::Result<()> {
    use rustix::process::{Resource, Rlimit, setrlimit};
    setrlimit(
        Resource::Core,
        Rlimit {
            current: Some(0),
            maximum: Some(0),
        },
    )
    .map_err(Into::into)
}

/// Credential errors. Messages are for the end user (see [`crate::i18n`]).
#[derive(Debug, thiserror::Error)]
pub enum SecretsError {
    /// No Secret Service (e.g. a session without GNOME Keyring/KWallet).
    #[error("{}", crate::trf!(
        "the system keyring is not available ({}); credentials will be asked \
         on every connection",
        "o chaveiro do sistema não está disponível ({}); as credenciais \
         serão pedidas a cada conexão",
        .0
    ))]
    Unavailable(String),
    /// Keyring locked or access denied.
    #[error("{}", crate::trf!(
        "the system keyring is locked or denied access ({})",
        "o chaveiro do sistema está bloqueado ou negou acesso ({})",
        .0
    ))]
    Locked(String),
    /// A required credential was not provided.
    #[error("{}", crate::trf!("credential not provided: {}", "credencial não informada: {}", describe(*.0)))]
    Missing(CredentialKind),
    /// The file with what is asked at every connection cannot be used: the
    /// keyring is left alone, as it may hold what the person asked not to keep.
    #[error("{}", crate::trf!(
        "could not read or write {}, which says what to ask at every connection \
         ({}); nothing was stored: fix the file or delete it",
        "não foi possível ler ou gravar {}, que diz o que perguntar a cada \
         conexão ({}); nada foi guardado: corrija o arquivo ou apague-o",
        .0, .1
    ))]
    AskFile(String, String),
    /// Profile id not valid as a keyring key.
    #[error("{}", crate::trf!("invalid profile id: {}", "id de perfil inválido: {}", .0))]
    InvalidProfile(String),
}

/// Name of the credential for the user.
#[must_use]
pub fn describe(kind: CredentialKind) -> &'static str {
    match kind {
        CredentialKind::Psk => crate::tr!("PSK (group key)", "PSK (chave do grupo)"),
        CredentialKind::XauthUser => crate::tr!("XAuth username", "usuário XAuth"),
        CredentialKind::XauthPassword => crate::tr!("XAuth password", "senha XAuth"),
        CredentialKind::EapIdentity => crate::tr!("username (EAP)", "usuário (EAP)"),
        CredentialKind::EapPassword => crate::tr!("password (EAP)", "senha (EAP)"),
        CredentialKind::ClientCert => crate::tr!("client certificate", "certificado do cliente"),
        CredentialKind::ClientKey => crate::tr!(
            "client certificate's private key",
            "chave privada do certificado do cliente"
        ),
        CredentialKind::TokenKey => crate::tr!(
            "certificate on the smartcard or token",
            "certificado no smartcard ou token"
        ),
        CredentialKind::TokenPin => {
            crate::tr!("smartcard or token PIN", "PIN do smartcard ou token")
        }
    }
}
