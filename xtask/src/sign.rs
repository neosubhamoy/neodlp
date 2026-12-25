//! Signs packages for the updater, with the key that Tauri's tools have used so far.

use crate::target::root;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use minisign::{KeyAlgorithm, KeyPair, PublicKey, SecretKey, SecretKeyBox};
use std::fs;
use std::path::Path;
use time::OffsetDateTime;

pub struct Signer {
    secret: SecretKey,
    public: PublicKey,
}

impl Signer {
    /// Reads the key from the environment, where Tauri's tools look for it.
    pub fn from_env() -> Result<Self, String> {
        let get = |name: &str| std::env::var(name).ok();
        let key = get("TAURI_SIGNING_PRIVATE_KEY").ok_or("TAURI_SIGNING_PRIVATE_KEY is not set")?;
        Self::new(&key, get("TAURI_SIGNING_PRIVATE_KEY_PASSWORD").unwrap_or_default())
    }

    fn new(key: &str, password: String) -> Result<Self, String> {
        let wrong = |e: &dyn std::fmt::Display| format!("The signing key can't be used: {e}");
        let key = BASE64_STANDARD.decode(key.trim()).map_err(|e| wrong(&e))?;
        let key = String::from_utf8(key).map_err(|e| wrong(&e))?;
        let key = SecretKeyBox::from_string(&key).map_err(|e| wrong(&e))?;
        let secret = key.into_secret_key(Some(password)).map_err(|e| wrong(&e))?;
        let public = PublicKey::from_secret_key(&secret).map_err(|e| wrong(&e))?;
        Ok(Self { secret, public })
    }

    /// The app refuses every other key.
    pub fn is_the_apps(&self) -> Result<bool, String> {
        Ok(self.public_key()? == app_key()?)
    }

    pub fn public_key(&self) -> Result<String, String> {
        let key = self.public.to_box().map_err(|e| e.to_string())?.to_string();
        // Its comment may differ.
        Ok(key.lines().last().unwrap_or_default().to_owned())
    }

    /// Writes `<package>.sig`. The updater only accepts it for this version.
    pub fn sign(&self, package: &Path, version: &str) -> Result<(), String> {
        let error = |e: std::io::Error| format!("{}: {e}", package.display());
        let name = package.file_name().ok_or("That is not a file")?.to_string_lossy();
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let comment = format!("timestamp:{now}\tfile:{name}\tversion:{version}");
        let file = fs::File::open(package).map_err(error)?;
        let about = Some("signature from neodlp");
        let signature =
            minisign::sign(Some(&self.public), &self.secret, file, Some(&comment), about).map_err(|e| e.to_string())?;
        fs::write(format!("{}.sig", package.display()), BASE64_STANDARD.encode(signature.to_string())).map_err(error)
    }
}

/// The last line of the key that is built into the app.
fn app_key() -> Result<String, String> {
    let path = root().join("crates/core/src/updater/signature.rs");
    let code = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let key = code.split('"').find(|text| text.starts_with("dW50cnVzdGVk")).ok_or("The app has no key")?;
    let key = BASE64_STANDARD.decode(key).map_err(|e| e.to_string())?;
    let key = String::from_utf8(key).map_err(|e| e.to_string())?;
    Ok(key.lines().last().unwrap_or_default().to_owned())
}

/// A key without a password for trying updates, never for a release. Returns the secret and the public one.
pub fn test_key() -> Result<(String, String), String> {
    let pair =
        KeyPair::generate_encrypted_keypair(KeyAlgorithm::Ed25519, Some(String::new())).map_err(|e| e.to_string())?;
    let secret = pair.sk.to_box(None).map_err(|e| e.to_string())?.to_string();
    let public = pair.pk.to_box().map_err(|e| e.to_string())?.to_string();
    Ok((BASE64_STANDARD.encode(secret), BASE64_STANDARD.encode(public)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(text: &str) -> String {
        String::from_utf8(BASE64_STANDARD.decode(text).unwrap()).unwrap()
    }

    #[test]
    fn a_signature_says_for_which_version_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("NeoDLP_1.0.0_x64-setup.exe");
        fs::write(&package, "app").unwrap();
        let (secret, public) = test_key().unwrap();
        Signer::new(&secret, String::new()).unwrap().sign(&package, "1.0.0").unwrap();

        // Checked like the app does.
        let signature = fs::read_to_string(dir.path().join("NeoDLP_1.0.0_x64-setup.exe.sig")).unwrap();
        let signature = minisign_verify::Signature::decode(&decode(&signature)).unwrap();
        let key = minisign_verify::PublicKey::decode(&decode(&public)).unwrap();
        key.verify(b"app", &signature, false).unwrap();
        assert!(key.verify(b"apq", &signature, false).is_err());
        assert!(signature.trusted_comment().split('\t').any(|part| part == "version:1.0.0"));
    }

    #[test]
    fn a_key_with_a_password_works_like_tauris() {
        let pair = KeyPair::generate_encrypted_keypair(KeyAlgorithm::Ed25519, Some("secret".into())).unwrap();
        let key = BASE64_STANDARD.encode(pair.sk.to_box(None).unwrap().to_string());
        assert!(Signer::new(&key, "secret".into()).is_ok());
        assert!(Signer::new(&key, "wrong".into()).is_err());
    }

    #[test]
    fn another_key_than_the_apps_is_noticed() {
        assert!(app_key().unwrap().starts_with("RW"));
        let (secret, _) = test_key().unwrap();
        assert_eq!(Signer::new(&secret, String::new()).unwrap().is_the_apps(), Ok(false));
    }
}
