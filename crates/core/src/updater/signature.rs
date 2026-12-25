//! Only files signed with our key are installed.

use base64::{prelude::BASE64_STANDARD, Engine as _};
use minisign_verify::{PublicKey, Signature};
use semver::Version;

/// The one in released versions. Losing its other half would end updates for everyone.
pub const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDNDM0I4ODcyODdGOTM4MDIKUldRQ09QbUhjb2c3UENGY1lFUVdTVWhucmJ4QzdGeW9sU3VHVFlGNWY5anZab2s4SU1rMWFsekMK";

/// The file has to be signed, and for this version: the manifest isn't signed, so on its own it
/// could pass off an old release with known flaws as a new one.
pub fn verify(file: &[u8], signature: &str, key: &str, version: &Version) -> Result<(), String> {
    let comment = check(file, signature, key)?;
    let signed = comment.split('\t').find_map(|pair| pair.strip_prefix("version:"));
    match signed {
        Some(signed) if Version::parse(signed.trim_start_matches('v')).is_ok_and(|signed| signed == *version) => Ok(()),
        Some(signed) => Err(format!("The update is said to be version {version}, but was signed as {signed}")),
        None => Err("The update's signature doesn't say for which version it is".into()),
    }
}

/// Returns what else was signed along with the file: tab-separated `name:value` pairs.
fn check(file: &[u8], signature: &str, key: &str) -> Result<String, String> {
    let error = |e: &dyn std::fmt::Display| format!("The update's signature is not valid: {e}");
    let key = PublicKey::decode(&decode(key).map_err(|e| error(&e))?).map_err(|e| error(&e))?;
    let signature = Signature::decode(&decode(signature).map_err(|e| error(&e))?).map_err(|e| error(&e))?;
    key.verify(file, &signature, false).map_err(|e| error(&e))?;
    // Only now can it be trusted.
    Ok(signature.trusted_comment().into())
}

/// Tauri's tools wrap keys and signatures in Base64 once more.
fn decode(text: &str) -> Result<String, String> {
    let bytes = BASE64_STANDARD.decode(text.trim()).map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
pub(super) mod testing {
    use super::*;
    use minisign::{sign, KeyAlgorithm, KeyPair};

    pub struct Signer(KeyPair);

    impl Signer {
        pub fn new() -> Self {
            Self(KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap())
        }

        pub fn key(&self) -> String {
            BASE64_STANDARD.encode(self.0.pk.to_box().unwrap().to_string())
        }

        pub fn sign(&self, file: &[u8], comment: &str) -> String {
            let signature = sign(Some(&self.0.pk), &self.0.sk, file, Some(comment), None).unwrap();
            BASE64_STANDARD.encode(signature.to_string())
        }

        pub fn sign_version(&self, file: &[u8], version: &str) -> String {
            self.sign(file, &format!("timestamp:1779860654\tfile:NeoDLP.exe\tversion:{version}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::Signer;
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn a_signed_file_is_accepted() {
        let signer = Signer::new();
        let signature = signer.sign_version(b"app", "1.0.0");
        assert_eq!(verify(b"app", &signature, &signer.key(), &version("1.0.0")), Ok(()));
    }

    #[test]
    fn a_changed_file_or_another_key_is_rejected() {
        let signer = Signer::new();
        let signature = signer.sign_version(b"app", "1.0.0");
        assert!(verify(b"apq", &signature, &signer.key(), &version("1.0.0")).is_err());
        assert!(verify(b"app", &signature, &Signer::new().key(), &version("1.0.0")).is_err());
        assert!(verify(b"app", &signature, PUBLIC_KEY, &version("1.0.0")).is_err());
        for broken in ["", "x", "eA=="] {
            assert!(verify(b"app", broken, &signer.key(), &version("1.0.0")).is_err());
        }
    }

    #[test]
    fn an_old_release_cannot_pose_as_a_new_one() {
        let signer = Signer::new();
        let check = |signature: String| verify(b"app", &signature, &signer.key(), &version("1.1.0"));
        assert!(check(signer.sign_version(b"app", "1.0.0")).unwrap_err().contains("1.0.0"));
        assert!(check(signer.sign(b"app", "timestamp:1\tfile:NeoDLP_1.1.0.exe")).is_err(), "it says no version");
        assert!(check(signer.sign(b"app", "file:x version:1.1.0")).is_err(), "part of another value");
    }

    /// Of `NeoDLP_0.4.5_x64-setup.exe`.
    #[test]
    fn released_signatures_belong_to_the_key() {
        let signature = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRQ09QbUhjb2c3UEJ6dlp2UnZ6TVhQQUtDeWRXWTRhc0pJeG1pY0VaTmI2U043c2tncVNzTXBqYk9TMkNiY1E5V2JrdEpoZHc1OEhpVkluYTBVeHZxRHV0NWNWeThDMGcwPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzc5ODYwNjU0CWZpbGU6TmVvRExQXzAuNC41X3g2NC1zZXR1cC5leGUKMDlvcWFsSVBFWWYyVWtLMlNiclROSHdXY3Y1eTVsaEhuSkozU2lJREpwL1FiMSttcFo2OTBwaWg2aVlJOXBNMVYzeUJ0L2dyWkZpUzIyQ2xFS2tzQkE9PQo=";
        let error = |key: &str| check(b"something else", signature, key).unwrap_err();
        assert_ne!(error(PUBLIC_KEY), error(&Signer::new().key()), "the key is right, only the file is not");
    }

    /// Downloads a released package (120 MB).
    #[tokio::test]
    #[ignore]
    async fn e2e_a_released_package_is_accepted() {
        let url = "https://github.com/neosubhamoy/neodlp/releases/download/v0.4.5/NeoDLP_0.4.5_amd64.deb";
        let get = |url: String| async move { reqwest::get(url).await.unwrap().error_for_status().unwrap().bytes().await.unwrap() };
        let (file, signature) = tokio::join!(get(url.into()), get(format!("{url}.sig")));
        let comment = check(&file, std::str::from_utf8(&signature).unwrap(), PUBLIC_KEY).unwrap();
        println!("{comment}");
        assert!(comment.contains("file:NeoDLP_0.4.5_amd64.deb"));
    }
}
