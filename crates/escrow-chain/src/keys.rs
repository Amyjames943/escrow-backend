//! Stellar keys and addresses. Secret keys live only inside [`Signer`], which never prints them.

use crate::error::ChainError;
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use escrow_core::security::sep53_hash;
use stellar_xdr::{AccountId, ContractId, Hash, PublicKey, ScAddress, Uint256};

pub fn account_bytes(g: &str) -> Result<[u8; 32], ChainError> {
    stellar_strkey::ed25519::PublicKey::from_string(g)
        .map(|k| k.0)
        .map_err(|_| ChainError::Invalid(format!("not a Stellar account address: {}", abbreviate(g))))
}

pub fn contract_bytes(c: &str) -> Result<[u8; 32], ChainError> {
    stellar_strkey::Contract::from_string(c).map(|k| k.0).map_err(|_| ChainError::Invalid(format!("not a contract id: {}", abbreviate(c))))
}

pub fn is_valid_account(g: &str) -> bool {
    account_bytes(g).is_ok()
}

pub fn account_strkey(bytes: [u8; 32]) -> String {
    stellar_strkey::ed25519::PublicKey(bytes).to_string().to_string()
}

pub fn contract_strkey(bytes: [u8; 32]) -> String {
    stellar_strkey::Contract(bytes).to_string().to_string()
}

fn abbreviate(s: &str) -> String {
    let t: String = s.chars().take(12).collect();
    if s.chars().count() > 12 { format!("{t}…") } else { t }
}

/// `G…` or `C…` as an XDR address.
pub fn sc_address(s: &str) -> Result<ScAddress, ChainError> {
    if s.starts_with('C') {
        Ok(ScAddress::Contract(ContractId(Hash(contract_bytes(s)?))))
    } else {
        Ok(ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(account_bytes(s)?)))))
    }
}

pub fn address_string(a: &ScAddress) -> Result<String, ChainError> {
    match a {
        ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(b)))) => Ok(account_strkey(*b)),
        ScAddress::Contract(ContractId(Hash(b))) => Ok(contract_strkey(*b)),
        other => Err(ChainError::Decode(format!("unsupported address kind: {other:?}"))),
    }
}

/// A signing identity. `Debug` shows only the public address.
pub struct Signer {
    key: SigningKey,
}

impl std::fmt::Debug for Signer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Signer").field("address", &self.address()).finish_non_exhaustive()
    }
}

impl Signer {
    pub fn from_secret(s: &str) -> Result<Self, ChainError> {
        let sk = stellar_strkey::ed25519::PrivateKey::from_string(s).map_err(|_| ChainError::Invalid("not a Stellar secret key".into()))?;
        Ok(Self { key: SigningKey::from_bytes(&sk.0) })
    }

    pub fn public_bytes(&self) -> [u8; 32] {
        self.key.verifying_key().to_bytes()
    }

    pub fn address(&self) -> String {
        account_strkey(self.public_bytes())
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.key.sign(message).to_bytes()
    }

    /// Last four bytes of the public key: the signature hint in a transaction.
    pub fn hint(&self) -> [u8; 4] {
        let p = self.public_bytes();
        [p[28], p[29], p[30], p[31]]
    }
}

/// Verifies an ed25519 signature made by the account `address` over `message`.
pub fn verify(address: &str, message: &[u8], signature: &[u8]) -> bool {
    let (Ok(pk), Ok(sig)) = (account_bytes(address), <[u8; 64]>::try_from(signature)) else {
        return false;
    };
    let Ok(vk) = VerifyingKey::from_bytes(&pk) else {
        return false;
    };
    vk.verify_strict(message, &Signature::from_bytes(&sig)).is_ok()
}

/// Verifies a wallet's SEP-53 `signMessage` result: a base64 ed25519 signature over
/// [`sep53_hash`]`(message)` = `sha256(b"Stellar Signed Message:\n" || utf8(message))`. Only the signature's
/// surrounding whitespace is trimmed; the message bytes are used exactly as stored.
pub fn verify_sep53(address: &str, message: &str, signature_b64: &str) -> bool {
    STANDARD.decode(signature_b64.trim()).is_ok_and(|sig| verify(address, &sep53_hash(message), &sig))
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A deterministic test identity: (secret strkey, signer).
    pub fn identity(seed: u8) -> (String, Signer) {
        let secret = stellar_strkey::Unredacted(stellar_strkey::ed25519::PrivateKey([seed; 32])).to_string();
        let signer = Signer::from_secret(&secret).unwrap();
        (secret, signer)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::identity;
    use super::*;

    #[test]
    fn address_round_trip() {
        let (_, s) = identity(7);
        let g = s.address();
        assert!(g.starts_with('G') && g.len() == 56);
        assert_eq!(account_bytes(&g).unwrap(), s.public_bytes());
        assert_eq!(address_string(&sc_address(&g).unwrap()).unwrap(), g);
    }

    #[test]
    fn contract_round_trip() {
        let c = "CCEKBPYCWKNTXIQLXJHVAF7RYGUZZ6MITA7VVJBOK5BHXUO44ELZ4F4V";
        let b = contract_bytes(c).unwrap();
        assert_eq!(contract_strkey(b), c);
        assert_eq!(address_string(&sc_address(c).unwrap()).unwrap(), c);
    }

    #[test]
    fn rejects_garbage_addresses() {
        for bad in ["", "G", "GABC", "not an address", "SABC"] {
            assert!(account_bytes(bad).is_err(), "{bad}");
            assert!(!is_valid_account(bad));
        }
        // a contract id is not an account
        assert!(!is_valid_account("CCEKBPYCWKNTXIQLXJHVAF7RYGUZZ6MITA7VVJBOK5BHXUO44ELZ4F4V"));
        // a checksum typo
        let (_, s) = identity(3);
        let mut g = s.address();
        g.replace_range(10..11, if &g[10..11] == "A" { "B" } else { "A" });
        assert!(!is_valid_account(&g));
    }

    #[test]
    fn sign_and_verify() {
        let (_, s) = identity(9);
        let sig = s.sign(b"hello");
        assert!(verify(&s.address(), b"hello", &sig));
        assert!(!verify(&s.address(), b"hellp", &sig));
        assert!(!verify(&identity(10).1.address(), b"hello", &sig));
        assert!(!verify(&s.address(), b"hello", &sig[..63]));
    }

    #[test]
    fn sep53_wallet_signature() {
        let (_, s) = identity(11);
        let msg = "SkillEscrow wallet link\nNonce: abc";
        let sig = STANDARD.encode(s.sign(&sep53_hash(msg)));
        assert!(verify_sep53(&s.address(), msg, &sig));
        assert!(!verify_sep53(&s.address(), "another message", &sig));
        assert!(!verify_sep53(&s.address(), msg, "not base64!!"));
        // signing the raw message without the SEP-53 prefix must NOT verify
        let raw = STANDARD.encode(s.sign(msg.as_bytes()));
        assert!(!verify_sep53(&s.address(), msg, &raw));
    }

    /// Test vectors. Seed and address from the SEP-53 spec ("Test cases"); the first two and the binary case
    /// are the spec's own signatures. The rest were produced by `Keypair.signMessage` in js-stellar-sdk 16.4.1
    /// (the SDK Freighter and the Stellar Wallets Kit build on) and `Keypair.sign_message` in py-stellar-sdk;
    /// both gave identical bytes (ed25519 is deterministic).
    const SEP53_SEED: &str = "SAKICEVQLYWGSOJS4WW7HZJWAHZVEEBS527LHK5V4MLJALYKICQCJXMW";
    const SEP53_ADDR: &str = "GBXFXNDLV4LSWA4VB7YIL5GBD7BVNR22SGBTDKMO2SBZZHDXSKZYCP7L";
    const SEP53_VECTORS: &[(&str, &str)] = &[
        ("Hello, World!", "fO5dbYhXUhBMhe6kId/cuVq/AfEnHRHEvsP8vXh03M1uLpi5e46yO2Q8rEBzu3feXQewcQE5GArp88u6ePK6BA=="),
        ("こんにちは、世界！", "CDU265Xs8y3OWbB/56H9jPgUss5G9A0qFuTqH2zs2YDgTm+++dIfmAEceFqB7bhfN3am59lCtDXrCtwH2k1GBA=="),
        ("trailing space ", "0Dl5Lsns4CX80rg1PdgI0GrjxMvHTPe+nKN4U6Nv9MYk/zO+oGMxhQnnYuXfeYvBX4UdA6mQeXAEDcKoxqyhAg=="),
        ("trailing newline\n", "z+MBTjYMU/Sx0fe1U7Rjd3jTQiXV29ONffJ5epxiqJ2o8VFEa+uZjjAoFk8VX9vT1BboZMg0PCRKKvR9trGBAg=="),
        ("  lead\ttab\r\n", "97o1fVuM6varvqMJ8x3hYHSka0n+ybDmTwTnBZIpIfHR6EjA5kJFzI5oeuWEtg5fm3XKNgPywbRm5fNUdi03DA=="),
        ("emoji 🔐 \u{e9} (precomposed)", "s3UoTDKyLMXf3kGqjU5M7ysNhPhnSDUInlkOBa+Uq9qcSArfUgBQY60+Qnp9PCkFdKOMhg7e83OQqKpS8WVOAQ=="),
        ("emoji 🔐 e\u{301} (decomposed)", "oCLc1TMI1BGRdTSzaV+B/korhME7ec+/zX8Y2DJJvHUMWm10madtp2opcJLgKhCV5bONQUnHXv9Hjyz1EpGZDw=="),
        (
            "SkillEscrow wallet link\nGitHub: octocat (583231)\nAddress: GBXFXNDLV4LSWA4VB7YIL5GBD7BVNR22SGBTDKMO2SBZZHDXSKZYCP7L\nNonce: 3f9a1c\nExpires: 2026-12-18T12:00:00Z",
            "1OYt+uETTifF+iuoDV3qIaVe/+G3xNQzw1f7JkOQnmUd7YsILPYPbRacjAze1NSpHME+YtDqMAIY0C7coxBsDQ==",
        ),
    ];

    #[test]
    fn sep53_published_vectors() {
        let s = Signer::from_secret(SEP53_SEED).unwrap();
        assert_eq!(s.address(), SEP53_ADDR);
        for (msg, sig) in SEP53_VECTORS {
            assert_eq!(STANDARD.encode(s.sign(&sep53_hash(msg))), *sig, "signing {msg:?}");
            assert!(verify_sep53(SEP53_ADDR, msg, sig), "verifying {msg:?}");
            // whitespace around the base64 is tolerated, whitespace in the message is not
            assert!(verify_sep53(SEP53_ADDR, msg, &format!(" {sig}\n")));
            if msg.trim() != *msg {
                assert!(!verify_sep53(SEP53_ADDR, msg.trim(), sig), "trimmed {msg:?} must not verify");
            }
        }
        // precomposed vs decomposed é are different bytes, so their signatures are not interchangeable
        assert!(!verify_sep53(SEP53_ADDR, "emoji 🔐 e\u{301} (decomposed)", SEP53_VECTORS[5].1));

        // the spec's binary case: the message is raw bytes, not UTF-8 text
        use sha2::{Digest, Sha256};
        let bytes = STANDARD.decode("2zZDP1sa1BVBfLP7TeeMk3sUbaxAkUhBhDiNdrksaFo=").unwrap();
        let hash = Sha256::new().chain_update(b"Stellar Signed Message:\n").chain_update(&bytes).finalize();
        let sig = STANDARD.decode("VA1+7hefNwv2NKScH6n+Sljj15kLAge+M2wE7fzFOf+L0MMbssA1mwfJZRyyrhBORQRle10X1Dxpx+UOI4EbDQ==").unwrap();
        assert!(verify(SEP53_ADDR, &hash, &sig));
    }

    #[test]
    fn signer_debug_hides_the_secret() {
        let (secret, s) = identity(5);
        let d = format!("{s:?}");
        assert!(d.contains(&s.address()));
        assert!(!d.contains(&secret));
    }

    #[test]
    fn hint_is_the_last_four_public_key_bytes() {
        let (_, s) = identity(5);
        assert_eq!(&s.hint(), &s.public_bytes()[28..]);
    }
}
