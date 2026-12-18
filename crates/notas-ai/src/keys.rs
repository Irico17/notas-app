use crate::prompts::{msg_with, Lang};
use crate::{Error, Result};

const SERVICE: &str = "notas-app";
const USER: &str = "anthropic-api-key";

fn entry() -> std::result::Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(SERVICE, USER)
}

fn kerr(e: keyring::Error) -> Error {
    Error(msg_with(Lang::Es, "keyring", &[("msg", &e.to_string())]))
}

/// Store the API key in the OS credential store.
pub fn set_api_key(key: &str) -> Result<()> {
    let key = key.trim();
    if key.is_empty() {
        return delete_api_key();
    }
    entry().map_err(kerr)?.set_password(key).map_err(kerr)
}

pub fn has_api_key() -> bool {
    get_api_key().is_some()
}

pub(crate) fn get_api_key() -> Option<String> {
    entry()
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.trim().is_empty())
}

/// Delete the stored key (no error if there is none).
pub fn delete_api_key() -> Result<()> {
    match entry().map_err(kerr)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(kerr(e)),
    }
}
