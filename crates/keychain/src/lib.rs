//! An app's secrets in the macOS Keychain, filed as generic passwords under the app's service and an account of the
//! app's choosing: `Keychain::new("Corkboard").save("workspace-id", key)`. Red Pen and Corkboard keep the tokens and
//! API keys pasted into their Settings this way, so none is ever in a settings file, a database or a log.
//!
//! What's saved is trimmed, as a pasted key often brings a newline with it.

use std::fmt;

use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

/// The secrets filed under one service, usually the app's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keychain {
    service: &'static str,
}

/// Why a secret couldn't be read or kept.
#[derive(Debug)]
pub enum Error {
    /// Nothing is filed under that account, or the person didn't allow the app to read it.
    Missing {
        service: &'static str,
        account: String,
    },
    /// What's filed isn't text.
    NotText,
    /// The Keychain refused, saying why.
    Keychain(security_framework::base::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Missing { service, account } => {
                write!(f, "nothing in the Keychain for {account} ({service})")
            }
            Error::NotText => write!(f, "what's in the Keychain isn't text"),
            Error::Keychain(error) => write!(f, "the Keychain: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl Keychain {
    pub const fn new(service: &'static str) -> Keychain {
        Keychain { service }
    }

    /// The secret filed under `account`.
    pub fn get(&self, account: &str) -> Result<String, Error> {
        let bytes = get_generic_password(self.service, account).map_err(|_| Error::Missing {
            service: self.service,
            account: account.to_string(),
        })?;
        let text = String::from_utf8(bytes).map_err(|_| Error::NotText)?;
        Ok(text.trim().to_string())
    }

    /// Files `secret` under `account`, trimmed, replacing what was there.
    pub fn save(&self, account: &str, secret: &str) -> Result<(), Error> {
        set_generic_password(self.service, account, secret.trim().as_bytes())
            .map_err(Error::Keychain)
    }

    /// Forgets what's filed under `account`. Nothing there is fine.
    pub fn remove(&self, account: &str) {
        let _ = delete_generic_password(self.service, account);
    }
}

#[cfg(test)]
mod tests {
    use super::Keychain;

    /// Uses the login Keychain, which may ask: `cargo test -p typecase-keychain -- --ignored`.
    #[test]
    #[ignore = "uses the login Keychain"]
    fn a_secret_comes_back_trimmed_and_goes() {
        let keychain = Keychain::new("Typecase tests");
        let account = format!("test-{}", std::process::id());
        keychain.save(&account, "  secret\n").unwrap();
        assert_eq!(keychain.get(&account).unwrap(), "secret");
        keychain.remove(&account);
        assert!(keychain.get(&account).is_err());
        keychain.remove(&account);
    }

    #[test]
    fn a_missing_secret_says_where_it_looked() {
        let error = Keychain::new("Typecase tests")
            .get("nobody-has-this-account")
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "nothing in the Keychain for nobody-has-this-account (Typecase tests)"
        );
    }
}
