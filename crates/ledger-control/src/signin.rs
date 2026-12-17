//! The one-time code of the approval page (M7, task 10b; `docs/design/m7-shared-services.md`, "Task 10b in detail").
//!
//! A person proves who they are on the page with a code from an authenticator app: TOTP (RFC 6238), six digits, new
//! every 30 seconds, made from a secret shared once, at enrolment. The agent posts the page's link, so the link can
//! never be the proof; the code comes from the person's own phone, which the agent cannot reach.
//!
//! This module is pure: the code, the window of the clock, the secret's text for the app, the seal that keeps the
//! secret unreadable in the database and its backups, and the one-time tokens of an enrolment link and a session. What
//! must hold under two sign-ins at once (the last step used, the wrong codes, the lock) is the database's.

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256, Sha512};

/// The hash of a code's HMAC. SHA-1 is the default because every authenticator app reads it; each enrolment records
/// its own, so that a person can move when their app reads another (decision 0009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlg {
    Sha1,
    Sha256,
    Sha512,
}

impl HashAlg {
    /// The name kept in the database, `sha1`, `sha256` or `sha512`; anything else is no hash of a code.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "sha1" => Some(Self::Sha1),
            "sha256" => Some(Self::Sha256),
            "sha512" => Some(Self::Sha512),
            _ => None,
        }
    }

    /// The name kept in the database.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
            Self::Sha512 => "sha512",
        }
    }

    /// The name an authenticator app reads, in a link: `SHA1`, `SHA256`, `SHA512`.
    fn app_name(self) -> &'static str {
        match self {
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
            Self::Sha512 => "SHA512",
        }
    }

    /// The length of the hash's output, and of a new secret for it (RFC 6238, 5.1).
    fn len(self) -> usize {
        match self {
            Self::Sha1 => 20,
            Self::Sha256 => 32,
            Self::Sha512 => 64,
        }
    }

    fn hmac(self, key: &[u8], message: &[u8]) -> Vec<u8> {
        fn with<M: Mac + KeyInit>(key: &[u8], message: &[u8]) -> Vec<u8> {
            let mut mac =
                <M as KeyInit>::new_from_slice(key).expect("an HMAC takes a key of any length");
            mac.update(message);
            mac.finalize().into_bytes().to_vec()
        }
        match self {
            Self::Sha1 => with::<Hmac<sha1::Sha1>>(key, message),
            Self::Sha256 => with::<Hmac<Sha256>>(key, message),
            Self::Sha512 => with::<Hmac<Sha512>>(key, message),
        }
    }
}

/// How a person's codes are made: the hash, the number of digits and the length of a step in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Totp {
    pub alg: HashAlg,
    pub digits: u32,
    pub period: u64,
}

impl Totp {
    /// Six digits every 30 seconds, by SHA-1: what every authenticator app makes.
    pub const DEFAULT: Totp = Totp {
        alg: HashAlg::Sha1,
        digits: 6,
        period: 30,
    };

    /// The step of a moment, in seconds since 1970.
    pub fn step(&self, unix: u64) -> u64 {
        unix / self.period.max(1)
    }

    /// The code of one step (RFC 6238, which is RFC 4226's HOTP with the step as its counter), zero-padded to its
    /// digits.
    pub fn code(&self, secret: &[u8], step: u64) -> String {
        let hash = self.alg.hmac(secret, &step.to_be_bytes());
        // RFC 4226, 5.3: the dynamic truncation
        let offset = usize::from(hash[hash.len() - 1] & 0x0f);
        let bin = u32::from_be_bytes([
            hash[offset] & 0x7f,
            hash[offset + 1],
            hash[offset + 2],
            hash[offset + 3],
        ]);
        let code = u64::from(bin) % 10_u64.pow(self.digits);
        format!("{code:0width$}", width = self.digits as usize)
    }

    /// The step a code belongs to, if it is right for a step of the clock or one either side of it, and later than the
    /// last step used: a code works once (RFC 6238, 5.2). `None` for a wrong code, one used, or one not written as a
    /// code.
    pub fn check(
        &self,
        secret: &[u8],
        unix: u64,
        code: &str,
        last_step: Option<u64>,
    ) -> Option<u64> {
        let typed = normalise(code, self.digits)?;
        let here = self.step(unix);
        [here.checked_sub(1), Some(here), here.checked_add(1)]
            .into_iter()
            .flatten()
            .filter(|step| last_step.is_none_or(|last| *step > last))
            .find(|step| same(self.code(secret, *step).as_bytes(), typed.as_bytes()))
    }
}

/// Two codes compared in the same time whatever they hold.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0_u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// A code as a person types it: spaces are allowed and dropped; then exactly its digits, or nothing.
pub fn normalise(code: &str, digits: u32) -> Option<String> {
    let typed: String = code.chars().filter(|c| *c != ' ').collect();
    (typed.len() == digits as usize && typed.bytes().all(|b| b.is_ascii_digit())).then_some(typed)
}

/// A new shared secret: as long as the hash's output (RFC 6238, 5.1), from the operating system's randomness.
pub fn new_secret(alg: HashAlg) -> Vec<u8> {
    let mut secret = vec![0_u8; alg.len()];
    getrandom::fill(&mut secret).expect("the operating system gives random bytes");
    secret
}

/// Base32 of RFC 4648, without padding: how an authenticator app reads a secret.
pub fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut text = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let (mut buffer, mut bits) = (0_u32, 0_u32);
    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        text.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
    }
    text
}

/// A part of a link, with every byte but the unreserved ones (RFC 3986, 2.3) written as `%XX`.
fn escaped(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The link an authenticator app reads from the QR code: the business as its issuer, the person's sign-in name as its
/// account, and how the codes are made.
pub fn otpauth(issuer: &str, account: &str, secret: &[u8], totp: &Totp) -> String {
    let issuer = escaped(issuer);
    format!(
        "otpauth://totp/{issuer}:{account}?secret={secret}&issuer={issuer}&algorithm={alg}&digits={digits}&period={period}",
        account = escaped(account),
        secret = base32(secret),
        alg = totp.alg.app_name(),
        digits = totp.digits,
        period = totp.period,
    )
}

/// The cipher that seals a code's secret, as it is kept beside each sealed secret.
pub const SEAL_ALG: &str = "aes-256-gcm";

/// The key that seals the secrets of the codes, read from the file the install makes (`secrets/page`, 64 hexadecimal
/// digits). A backup of the database without it cannot make a code.
pub struct Seal {
    key: LessSafeKey,
    key_id: String,
}

impl Seal {
    /// A key from its file's text: 64 hexadecimal digits, a line's end allowed.
    pub fn from_hex(text: &str) -> Result<Self, String> {
        let hex = text.strip_suffix('\n').unwrap_or(text);
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(String::from(
                "the page's key is 64 hexadecimal digits on one line",
            ));
        }
        let bytes: Vec<u8> = (0..32)
            .map(|i| {
                u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("checked as hexadecimal")
            })
            .collect();
        let key_id = Sha512::digest(&bytes)[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let key = UnboundKey::new(&AES_256_GCM, &bytes)
            .map_err(|_| String::from("the page's key is not a key"))?;
        Ok(Self {
            key: LessSafeKey::new(key),
            key_id,
        })
    }

    /// The key's name, kept beside each secret it sealed: the first 16 hexadecimal digits of its SHA-512 digest.
    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    /// A secret sealed for one row: a fresh nonce, then the secret and its tag. `bound` (the business and the actor) is
    /// authenticated with it, so a sealed secret copied to another row does not open.
    pub fn seal(&self, secret: &[u8], bound: &[u8]) -> Vec<u8> {
        let mut nonce = [0_u8; NONCE_LEN];
        getrandom::fill(&mut nonce).expect("the operating system gives random bytes");
        let mut sealed = secret.to_vec();
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(bound),
                &mut sealed,
            )
            .expect("AES-256-GCM seals a short secret");
        [nonce.as_slice(), &sealed].concat()
    }

    /// The secret, if it was sealed by this key for this row and not changed since.
    pub fn open(&self, sealed: &[u8], bound: &[u8]) -> Option<Vec<u8>> {
        let (nonce, body) = sealed.split_at_checked(NONCE_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut body = body.to_vec();
        let opened = self
            .key
            .open_in_place(nonce, Aad::from(bound), &mut body)
            .ok()?;
        Some(opened.to_vec())
    }
}

/// A one-time token, for an enrolment link or a session: 256 bits, as 64 hexadecimal digits.
pub fn token() -> String {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system gives random bytes");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// How a token is kept: its SHA-512 digest (decision 0009).
pub fn token_digest(token: &str) -> Vec<u8> {
    Sha512::digest(token.as_bytes()).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA1_SECRET: &[u8] = b"12345678901234567890";
    const SHA256_SECRET: &[u8] = b"12345678901234567890123456789012";
    const SHA512_SECRET: &[u8] =
        b"1234567890123456789012345678901234567890123456789012345678901234";

    fn eight(alg: HashAlg) -> Totp {
        Totp {
            alg,
            digits: 8,
            period: 30,
        }
    }

    #[test]
    fn the_codes_are_rfc_6238s_own_test_values() {
        // RFC 6238, appendix B: the time, then the code by SHA-1, SHA-256 and SHA-512
        let table: [(u64, &str, &str, &str); 6] = [
            (59, "94287082", "46119246", "90693936"),
            (1111111109, "07081804", "68084774", "25091201"),
            (1111111111, "14050471", "67062674", "99943326"),
            (1234567890, "89005924", "91819424", "93441116"),
            (2000000000, "69279037", "90698825", "38618901"),
            (20000000000, "65353130", "77737706", "47863826"),
        ];
        for (time, sha1, sha256, sha512) in table {
            for (alg, secret, expected) in [
                (HashAlg::Sha1, SHA1_SECRET, sha1),
                (HashAlg::Sha256, SHA256_SECRET, sha256),
                (HashAlg::Sha512, SHA512_SECRET, sha512),
            ] {
                let totp = eight(alg);
                assert_eq!(
                    totp.code(secret, totp.step(time)),
                    expected,
                    "{alg:?} at {time}"
                );
            }
        }
    }

    #[test]
    fn six_digits_are_rfc_4226s_own_test_values() {
        // RFC 4226, appendix D: HOTP of the same secret, counters 0 to 9; TOTP's step is that counter
        let expected = [
            "755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583",
            "399871", "520489",
        ];
        for (step, code) in expected.iter().enumerate() {
            assert_eq!(
                Totp::DEFAULT.code(SHA1_SECRET, step as u64),
                *code,
                "step {step}"
            );
        }
        assert_eq!(Totp::DEFAULT.step(59), 1);
        assert_eq!(Totp::DEFAULT.step(60), 2);
        assert_eq!(Totp::DEFAULT.step(0), 0);
    }

    #[test]
    fn a_code_is_right_for_its_step_or_one_either_side_and_works_once() {
        let totp = Totp::DEFAULT;
        let now = 1_765_000_000_u64;
        let here = totp.step(now);
        let code = |step: u64| totp.code(SHA1_SECRET, step);
        assert_eq!(totp.check(SHA1_SECRET, now, &code(here), None), Some(here));
        assert_eq!(
            totp.check(SHA1_SECRET, now, &code(here - 1), None),
            Some(here - 1),
            "a step late"
        );
        assert_eq!(
            totp.check(SHA1_SECRET, now, &code(here + 1), None),
            Some(here + 1),
            "a step early"
        );
        assert_eq!(
            totp.check(SHA1_SECRET, now, &code(here - 2), None),
            None,
            "two steps late"
        );
        assert_eq!(
            totp.check(SHA1_SECRET, now, &code(here + 2), None),
            None,
            "two steps early"
        );
        // once: a step already used, or one before it, is refused
        assert_eq!(totp.check(SHA1_SECRET, now, &code(here), Some(here)), None);
        assert_eq!(
            totp.check(SHA1_SECRET, now, &code(here - 1), Some(here)),
            None
        );
        assert_eq!(
            totp.check(SHA1_SECRET, now, &code(here + 1), Some(here)),
            Some(here + 1)
        );
        // as a person types it
        let spaced = format!("{} {}", &code(here)[..3], &code(here)[3..]);
        assert_eq!(totp.check(SHA1_SECRET, now, &spaced, None), Some(here));
        // another secret's code
        assert_eq!(
            totp.check(b"another secret, twenty", now, &code(here), None),
            None
        );
        assert_eq!(totp.check(SHA1_SECRET, now, "", None), None);
    }

    #[test]
    fn a_code_is_typed_as_its_digits_only() {
        assert_eq!(normalise("492117", 6).as_deref(), Some("492117"));
        assert_eq!(normalise(" 492 117 ", 6).as_deref(), Some("492117"));
        assert_eq!(normalise("49211", 6), None);
        assert_eq!(normalise("4921170", 6), None);
        assert_eq!(normalise("49a117", 6), None);
        assert_eq!(normalise("492-117", 6), None);
        assert_eq!(
            normalise("４９２１１７", 6),
            None,
            "digits of another script"
        );
        assert_eq!(normalise("", 6), None);
    }

    #[test]
    fn a_secret_is_written_for_the_app_in_base32() {
        // RFC 4648, section 10, without the padding an app does not want
        for (bytes, text) in [
            ("", ""),
            ("f", "MY"),
            ("fo", "MZXQ"),
            ("foo", "MZXW6"),
            ("foob", "MZXW6YQ"),
            ("fooba", "MZXW6YTB"),
            ("foobar", "MZXW6YTBOI"),
        ] {
            assert_eq!(base32(bytes.as_bytes()), text, "{bytes:?}");
        }
        assert_eq!(base32(SHA1_SECRET), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    }

    #[test]
    fn the_apps_link_names_the_business_the_person_and_how_codes_are_made() {
        assert_eq!(
            // a secret of four bytes, seven letters of base32: the secret scan refuses a longer one written out,
            // even the RFC's public test key
            otpauth("Bugis Shoes", "mei", b"foob", &Totp::DEFAULT),
            "otpauth://totp/Bugis%20Shoes:mei?secret=MZXW6YQ&issuer=Bugis%20Shoes&algorithm=SHA1&digits=6&period=30"
        );
        // a name with a colon, an ampersand or a question mark cannot change the link's parts
        let odd = otpauth("A&B: Shoes?", "mei", SHA1_SECRET, &Totp::DEFAULT);
        assert!(
            odd.starts_with("otpauth://totp/A%26B%3A%20Shoes%3F:mei?secret="),
            "{odd}"
        );
        assert!(odd.contains("&issuer=A%26B%3A%20Shoes%3F&"), "{odd}");
        let sha512 = Totp {
            alg: HashAlg::Sha512,
            ..Totp::DEFAULT
        };
        assert!(
            otpauth("Bugis Shoes", "mei", SHA512_SECRET, &sha512).contains("&algorithm=SHA512&")
        );
    }

    #[test]
    fn the_hashes_are_named_as_kept() {
        for alg in [HashAlg::Sha1, HashAlg::Sha256, HashAlg::Sha512] {
            assert_eq!(HashAlg::parse(alg.name()), Some(alg));
        }
        assert_eq!(HashAlg::Sha1.name(), "sha1");
        assert_eq!(HashAlg::Sha512.app_name(), "SHA512");
        assert_eq!(HashAlg::parse("md5"), None);
        assert_eq!(HashAlg::parse("SHA1"), None, "kept in lower case only");
    }

    #[test]
    fn a_new_secret_is_as_long_as_its_hash_and_never_the_same() {
        assert_eq!(new_secret(HashAlg::Sha1).len(), 20);
        assert_eq!(new_secret(HashAlg::Sha256).len(), 32);
        assert_eq!(new_secret(HashAlg::Sha512).len(), 64);
        assert_ne!(new_secret(HashAlg::Sha1), new_secret(HashAlg::Sha1));
    }

    const KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    #[test]
    fn a_secret_sealed_opens_only_with_its_key_for_its_row() {
        let seal = Seal::from_hex(&format!("{KEY}\n")).expect("a key of 64 hexadecimal digits");
        let sealed = seal.seal(SHA1_SECRET, b"business/mei");
        assert_eq!(
            seal.open(&sealed, b"business/mei").as_deref(),
            Some(SHA1_SECRET)
        );
        assert!(
            !sealed.windows(SHA1_SECRET.len()).any(|w| w == SHA1_SECRET),
            "the secret is not in it as it is"
        );
        assert_ne!(
            seal.seal(SHA1_SECRET, b"business/mei"),
            sealed,
            "a fresh nonce each time"
        );
        // another row, another key, a changed byte
        assert_eq!(seal.open(&sealed, b"business/owner"), None);
        let other = Seal::from_hex(&KEY.replace("00", "ff")).expect("another key");
        assert_eq!(other.open(&sealed, b"business/mei"), None);
        let mut changed = sealed.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        assert_eq!(seal.open(&changed, b"business/mei"), None);
        assert_eq!(
            seal.open(&sealed[..10], b"business/mei"),
            None,
            "too short to be sealed"
        );
        // the key's name, the same for the same key, and not the key
        assert_eq!(seal.key_id().len(), 16);
        assert_eq!(
            Seal::from_hex(KEY).expect("the same key").key_id(),
            seal.key_id()
        );
        assert_ne!(other.key_id(), seal.key_id());
        assert!(!KEY.contains(seal.key_id()));
    }

    #[test]
    fn a_key_is_64_hexadecimal_digits() {
        assert!(Seal::from_hex(KEY).is_ok());
        assert!(Seal::from_hex(&KEY[..62]).is_err());
        assert!(Seal::from_hex(&format!("{KEY}00")).is_err());
        assert!(Seal::from_hex(&KEY.replace('a', "g")).is_err());
        assert!(
            Seal::from_hex(&format!("{KEY}\n\n")).is_err(),
            "one line's end, no more"
        );
        assert!(Seal::from_hex("").is_err());
    }

    #[test]
    fn a_token_is_256_bits_kept_as_its_sha512_digest() {
        let (one, two) = (token(), token());
        assert_eq!(one.len(), 64);
        assert!(
            one.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        assert_ne!(one, two);
        assert_eq!(token_digest(&one).len(), 64);
        assert_eq!(token_digest(&one), token_digest(&one));
        assert_ne!(token_digest(&one), token_digest(&two));
        // SHA-512 of "abc" (FIPS 180-2's own example)
        assert_eq!(
            token_digest("abc")[..8],
            [0xdd, 0xaf, 0x35, 0xa1, 0x93, 0x61, 0x7a, 0xba]
        );
    }
}
