//! Credentials the person chose to type at every connection (ADR-0034).
//!
//! The choice is the person's, for a profile on this computer, so it is not
//! in the profile, which is shared with colleagues: it lives next to them, in
//! `$XDG_CONFIG_HOME/ikebox/ask-every-time.json` (0600), with the names of the
//! fields and never their values.
//!
//! [`Credentials::load`](super::Credentials::load) and
//! [`Credentials::save`](super::Credentials::save) take the choice as an
//! argument: what is asked every time is neither read from the keyring nor
//! stored in it. A file that cannot be read is an error, never "nothing was
//! chosen": that would store a password the person asked not to keep.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::SecretsError;
use crate::profiles::{CredentialKind, Profile, ProfileStore, read_profile_file, write_private};

/// File format version.
const VERSION: u32 = 1;

/// What can be chosen: the fields the person types and that could otherwise
/// be remembered.
const CHOICES: [CredentialKind; 5] = [
    CredentialKind::Psk,
    CredentialKind::XauthUser,
    CredentialKind::XauthPassword,
    CredentialKind::EapIdentity,
    CredentialKind::EapPassword,
];

/// The credentials of one profile asked at every connection, by choice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AskEveryTime(Vec<CredentialKind>);

impl AskEveryTime {
    /// Nothing chosen: everything may be remembered.
    #[must_use]
    pub fn nothing() -> Self {
        Self::default()
    }

    /// The choice among the credentials `profile` needs; the others are
    /// dropped (a certificate is never typed, and a one-time password or a
    /// PIN is always asked anyway).
    #[must_use]
    pub fn of(profile: &Profile, kinds: &[CredentialKind]) -> Self {
        let choices = Self::choices(profile);
        Self(choices.into_iter().filter(|k| kinds.contains(k)).collect())
    }

    /// What can be chosen for `profile`.
    #[must_use]
    pub fn choices(profile: &Profile) -> Vec<CredentialKind> {
        let mut kinds = profile.storable_credentials();
        kinds.retain(|k| CHOICES.contains(k));
        kinds
    }

    /// Is this credential asked at every connection, by choice?
    #[must_use]
    pub fn contains(&self, kind: CredentialKind) -> bool {
        self.0.contains(&kind)
    }

    /// The chosen credentials.
    #[must_use]
    pub fn kinds(&self) -> &[CredentialKind] {
        &self.0
    }

    /// The credentials of `profile` that may be in the keyring.
    #[must_use]
    pub fn storable(&self, profile: &Profile) -> Vec<CredentialKind> {
        let mut kinds = profile.storable_credentials();
        kinds.retain(|k| !self.contains(*k));
        kinds
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AskFile {
    version: u32,
    profiles: BTreeMap<String, Vec<CredentialKind>>,
}

impl Default for AskFile {
    fn default() -> Self {
        Self {
            version: VERSION,
            profiles: BTreeMap::new(),
        }
    }
}

/// Where the choices are kept: one file for all the profiles.
#[derive(Debug, Clone)]
pub struct AskStore {
    path: PathBuf,
}

impl AskStore {
    /// The file next to the profiles directory.
    ///
    /// # Errors
    /// Neither `XDG_CONFIG_HOME` nor `HOME` is set.
    pub fn open_default() -> Result<Self, SecretsError> {
        let file = "ask-every-time.json";
        let profiles = ProfileStore::default_dir()
            .map_err(|e| SecretsError::AskFile(file.to_owned(), e.to_string()))?;
        Ok(Self::new(profiles.with_file_name(file)))
    }

    /// A specific file.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// The choice for `profile` (nothing, if none was made).
    ///
    /// # Errors
    /// The file exists and cannot be read or understood.
    pub fn load(&self, profile: &Profile) -> Result<AskEveryTime, SecretsError> {
        let file = self.read()?;
        Ok(file
            .profiles
            .get(&profile.id)
            .map_or_else(AskEveryTime::nothing, |kinds| {
                AskEveryTime::of(profile, kinds)
            }))
    }

    /// Replaces the choice for `profile`.
    ///
    /// # Errors
    /// The file cannot be read or written.
    pub fn save(&self, profile: &Profile, ask: &AskEveryTime) -> Result<(), SecretsError> {
        self.replace(&profile.id, ask.kinds())
    }

    /// Forgets the choice for a deleted profile, so that another one with the
    /// same id does not inherit it.
    ///
    /// # Errors
    /// As [`Self::save`].
    pub fn remove(&self, profile_id: &str) -> Result<(), SecretsError> {
        self.replace(profile_id, &[])
    }

    fn replace(&self, id: &str, kinds: &[CredentialKind]) -> Result<(), SecretsError> {
        let mut file = self.read()?;
        let previous = if kinds.is_empty() {
            file.profiles.remove(id)
        } else {
            file.profiles.insert(id.to_owned(), kinds.to_vec())
        };
        if previous.as_deref().unwrap_or_default() == kinds {
            return Ok(());
        }
        let json = serde_json::to_vec_pretty(&file).map_err(|e| self.error(&e))?;
        write_private(&self.path, &json).map_err(|e| self.error(&e))
    }

    fn read(&self) -> Result<AskFile, SecretsError> {
        if !Path::try_exists(&self.path).map_err(|e| self.error(&e))? {
            return Ok(AskFile::default());
        }
        let text = read_profile_file(&self.path).map_err(|e| self.error(&e))?;
        let file: AskFile = serde_json::from_str(&text).map_err(|e| self.error(&e))?;
        if file.version != VERSION {
            return Err(self.error(&format!("version {}", file.version)));
        }
        Ok(file)
    }

    fn error(&self, why: &dyn std::fmt::Display) -> SecretsError {
        SecretsError::AskFile(self.path.display().to_string(), why.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::profiles::parse_profile;

    fn profile() -> Profile {
        parse_profile(include_str!(
            "../../../../presets/example-ikev1-aggressive-xauth.json"
        ))
        .expect("preset")
    }

    fn store() -> (tempfile::TempDir, AskStore) {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = AskStore::new(dir.path().join("ikebox/ask-every-time.json"));
        (dir, store)
    }

    #[test]
    fn the_choice_is_kept_per_profile_in_a_private_file() {
        let (_dir, store) = store();
        let office = profile();
        let mut lab = profile();
        lab.id = "lab".to_owned();
        assert_eq!(store.load(&office).expect("load"), AskEveryTime::nothing());
        assert!(!store.path.exists(), "reading does not create the file");

        let password = AskEveryTime::of(&office, &[CredentialKind::XauthPassword]);
        store.save(&office, &password).expect("save");
        assert_eq!(store.load(&office).expect("load"), password);
        assert_eq!(store.load(&lab).expect("load"), AskEveryTime::nothing());
        let mode = std::fs::metadata(&store.path).expect("file").permissions();
        assert_eq!(mode.mode() & 0o777, 0o600);
        let text = std::fs::read_to_string(&store.path).expect("text");
        assert!(text.contains("\"xauth-password\""), "{text}");

        store.remove(&office.id).expect("remove");
        assert_eq!(store.load(&office).expect("load"), AskEveryTime::nothing());
    }

    #[test]
    fn a_file_that_cannot_be_understood_is_an_error() {
        let (_dir, store) = store();
        let p = profile();
        let all = AskEveryTime::of(&p, &AskEveryTime::choices(&p));
        store.save(&p, &all).expect("save");
        for broken in [
            "",
            "{",
            r#"{"version":2,"profiles":{}}"#,
            r#"{"version":1,"profiles":{"example-legacy":["something-new"]}}"#,
        ] {
            std::fs::write(&store.path, broken).expect("write");
            let err = store.load(&p).expect_err(broken).to_string();
            assert!(err.contains("ask-every-time.json"), "{err}");
            assert!(store.save(&p, &all).is_err(), "{broken}: not overwritten");
            assert_eq!(std::fs::read_to_string(&store.path).expect("text"), broken);
        }
    }

    #[test]
    fn only_typed_credentials_that_could_be_remembered_can_be_chosen() {
        let mut p = profile();
        assert_eq!(
            AskEveryTime::choices(&p),
            [
                CredentialKind::Psk,
                CredentialKind::XauthUser,
                CredentialKind::XauthPassword
            ]
        );
        p.auth.local[1].otp = true;
        let ask = AskEveryTime::of(
            &p,
            &[
                CredentialKind::XauthPassword,
                CredentialKind::XauthUser,
                CredentialKind::EapPassword,
                CredentialKind::ClientKey,
            ],
        );
        assert_eq!(ask.kinds(), [CredentialKind::XauthUser]);
        assert_eq!(ask.storable(&p), [CredentialKind::Psk]);
    }
}
