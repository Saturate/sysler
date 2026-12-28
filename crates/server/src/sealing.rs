use std::sync::Arc;

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};

pub(crate) const KEY_LENGTH: usize = 32;

#[derive(Clone)]
pub(crate) struct Seal(Arc<RandomizedNonceKey>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CannotSeal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CannotOpen;

pub(crate) fn key_from(hexadecimal: &str) -> Option<[u8; KEY_LENGTH]> {
    if !hexadecimal.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let (digits, rest) = hexadecimal.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let bytes: Option<Vec<u8>> = digits
        .iter()
        .map(|pair| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok())
        .collect();
    bytes?.try_into().ok()
}

impl Seal {
    pub(crate) fn new(key: &[u8; KEY_LENGTH]) -> Option<Self> {
        let key = RandomizedNonceKey::new(&AES_256_GCM, key).ok()?;
        Some(Self(Arc::new(key)))
    }

    pub(crate) fn seal(&self, text: &str, belonging: &[u8]) -> Result<Vec<u8>, CannotSeal> {
        let mut text = text.as_bytes().to_vec();
        let nonce = self
            .0
            .seal_in_place_append_tag(Aad::from(belonging), &mut text)
            .map_err(|_| CannotSeal)?;
        Ok([nonce.as_ref().as_slice(), &text].concat())
    }

    pub(crate) fn open(&self, sealed: &[u8], belonging: &[u8]) -> Result<String, CannotOpen> {
        let (nonce, text) = sealed.split_at_checked(NONCE_LEN).ok_or(CannotOpen)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| CannotOpen)?;
        let mut text = text.to_vec();
        let text = self
            .0
            .open_in_place(nonce, Aad::from(belonging), &mut text)
            .map_err(|_| CannotOpen)?;
        let text = str::from_utf8(text).map_err(|_| CannotOpen)?;
        Ok(text.to_owned())
    }
}
