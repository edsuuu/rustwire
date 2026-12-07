use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

pub(crate) struct SnapshotSigner;

impl SnapshotSigner {
    /// `"<hex hmac-sha256>.<json>"`.
    pub(crate) fn sign_snapshot(key: &[u8], json: &str) -> String {
        format!("{}.{json}", hex::encode(Self::compute_mac(key, json).finalize().into_bytes()))
    }

    /// The JSON of a snapshot whose MAC matches (compared in constant time).
    pub(crate) fn verify_snapshot_signature<'snapshot>(key: &[u8], snapshot: &'snapshot str) -> Option<&'snapshot str> {
        let (tag, json) = snapshot.split_once('.')?;
        Self::compute_mac(key, json).verify_slice(&hex::decode(tag).ok()?).ok()?;
        Some(json)
    }

    fn compute_mac(key: &[u8], json: &str) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts a key of any length");
        mac.update(json.as_bytes());
        mac
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_signed_bytes_verify() {
        let verify = SnapshotSigner::verify_snapshot_signature;
        let signed = SnapshotSigner::sign_snapshot(&[7; 32], r#"{"a.b":1}"#);
        assert_eq!(verify(&[7; 32], &signed), Some(r#"{"a.b":1}"#));
        assert_eq!(verify(&[8; 32], &signed), None);
        assert_eq!(verify(&[7; 32], &signed.replace('1', "2")), None);
        assert_eq!(verify(&[7; 32], "nodot"), None);
    }
}
