//! Windows Credential Manager wrapper via `keyring`.
//!
//! Secrets are keyed by service `Krakel` and account name. Never log values.

use keyring::{Entry, Error as KeyringError};

pub const SERVICE: &str = "Krakel";
pub const SPOTIFY_SOLOIST_API_KEY: &str = "spotify-soloist-api-key";
pub const SPOTIFY_CLIENT_ID: &str = "spotify-client-id";
pub const SPOTIFY_REFRESH_TOKEN: &str = "spotify-refresh-token";
pub const SPOTIFYSYNC_DEVICE_TOKEN: &str = "spotifysync-device-token";
pub const DISCORD_CLIENT_ID: &str = "discord-client-id";

#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("keyring error: {0}")]
    Keyring(#[from] KeyringError),
    #[error("secret name must not be empty")]
    EmptyName,
    #[error("secret value must not be empty")]
    EmptyValue,
}

fn entry(name: &str) -> Result<Entry, SecretError> {
    if name.trim().is_empty() {
        return Err(SecretError::EmptyName);
    }
    Ok(Entry::new(SERVICE, name)?)
}

pub fn set_secret(name: &str, value: &str) -> Result<(), SecretError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(SecretError::EmptyValue);
    }
    entry(name)?.set_password(trimmed)?;
    Ok(())
}

/// Returns `None` when the secret has not been stored yet.
pub fn get_secret(name: &str) -> Result<Option<String>, SecretError> {
    match entry(name)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(err) => Err(err.into()),
    }
}

pub fn delete_secret(name: &str) -> Result<bool, SecretError> {
    match entry(name)?.delete_credential() {
        Ok(()) => Ok(true),
        Err(KeyringError::NoEntry) => Ok(false),
        Err(err) => Err(err.into()),
    }
}

pub fn has_secret(name: &str) -> Result<bool, SecretError> {
    Ok(get_secret(name)?.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_names_are_distinct() {
        let names = [
            SPOTIFY_SOLOIST_API_KEY,
            SPOTIFY_CLIENT_ID,
            SPOTIFY_REFRESH_TOKEN,
            SPOTIFYSYNC_DEVICE_TOKEN,
            DISCORD_CLIENT_ID,
        ];
        for (i, left) in names.iter().enumerate() {
            for right in names.iter().skip(i + 1) {
                assert_ne!(left, right);
            }
        }
    }

    #[test]
    fn empty_values_are_rejected_before_touching_keyring() {
        assert!(matches!(
            set_secret(SPOTIFY_CLIENT_ID, "   "),
            Err(SecretError::EmptyValue)
        ));
        assert!(matches!(get_secret(" "), Err(SecretError::EmptyName)));
    }
}
