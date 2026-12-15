//! Make a fresh in-memory client identity for one user-initiated setup.
//! Android generates the key. Both the TLS certificate and Android's
//! public-key record are derived from that same pair.
use base64::{Engine, engine::general_purpose::STANDARD};
use jni::{
    JNIEnv,
    objects::{JByteArray, JObject},
};
use ring::{
    rand::SystemRandom,
    signature::{RSA_PKCS1_SHA256, RsaKeyPair},
};
use zeroize::Zeroizing;

pub(super) struct Identity {
    pub private: Zeroizing<Vec<u8>>,
    pub certificate: Vec<u8>,
    pub public: Vec<u8>,
}

fn encoded(env: &mut JNIEnv, obj: &JObject, name: &str) -> jni::errors::Result<Vec<u8>> {
    let bytes = JByteArray::from(env.call_method(obj, name, "()[B", &[])?.l()?);
    env.convert_byte_array(bytes)
}

impl Identity {
    pub fn generate(env: &mut JNIEnv) -> jni::errors::Result<Option<Self>> {
        let algorithm = env.new_string("RSA")?;
        let generator = env
            .call_static_method(
                "java/security/KeyPairGenerator",
                "getInstance",
                "(Ljava/lang/String;)Ljava/security/KeyPairGenerator;",
                &[(&algorithm).into()],
            )?
            .l()?;
        env.call_method(&generator, "initialize", "(I)V", &[2048.into()])?;
        let pair = env
            .call_method(
                &generator,
                "generateKeyPair",
                "()Ljava/security/KeyPair;",
                &[],
            )?
            .l()?;
        let public = env
            .call_method(&pair, "getPublic", "()Ljava/security/PublicKey;", &[])?
            .l()?;
        let private = env
            .call_method(&pair, "getPrivate", "()Ljava/security/PrivateKey;", &[])?
            .l()?;
        let exponent = env
            .call_method(
                &public,
                "getPublicExponent",
                "()Ljava/math/BigInteger;",
                &[],
            )?
            .l()?;
        let modulus = env
            .call_method(&public, "getModulus", "()Ljava/math/BigInteger;", &[])?
            .l()?;
        let bits = env.call_method(&modulus, "bitLength", "()I", &[])?.i()?;
        if bits != 2048 || env.call_method(&exponent, "intValue", "()I", &[])?.i()? != 65537 {
            return Ok(None);
        }
        let one = env
            .get_static_field("java/math/BigInteger", "ONE", "Ljava/math/BigInteger;")?
            .l()?;
        let power = env
            .call_method(
                &one,
                "shiftLeft",
                "(I)Ljava/math/BigInteger;",
                &[4096.into()],
            )?
            .l()?;
        let rr = env
            .call_method(
                &power,
                "mod",
                "(Ljava/math/BigInteger;)Ljava/math/BigInteger;",
                &[(&modulus).into()],
            )?
            .l()?;
        let public_bytes = encoded(env, &public, "getEncoded")?;
        let n = encoded(env, &modulus, "toByteArray")?;
        let rr = encoded(env, &rr, "toByteArray")?;
        let Some(public) = android_key(&n, &rr) else {
            return Ok(None);
        };
        let bytes = JByteArray::from(env.call_method(&private, "getEncoded", "()[B", &[])?.l()?);
        let private = Zeroizing::new(env.convert_byte_array(&bytes)?);
        env.set_byte_array_region(&bytes, 0, &vec![0; private.len()])?;
        Ok(
            certificate(&public_bytes, &private).map(|certificate| Self {
                private,
                certificate,
                public,
            }),
        )
    }
}

fn android_key(n: &[u8], rr: &[u8]) -> Option<Vec<u8>> {
    // BigInteger uses a sign byte. android_pubkey uses two unsigned,
    // little-endian arrays of exactly 64 words.
    let little = |bytes: &[u8]| {
        let bytes = bytes.strip_prefix(&[0]).unwrap_or(bytes);
        if bytes.len() > 256 {
            return None;
        }
        let mut out = [0; 256];
        for (slot, &value) in out.iter_mut().zip(bytes.iter().rev()) {
            *slot = value;
        }
        Some(out)
    };
    let n = little(n)?;
    if n[0] & 1 == 0 || n[255] < 128 {
        return None;
    }
    let low = u32::from_le_bytes(n[..4].try_into().ok()?);
    // Newton's iteration doubles the number of correct inverse bits at
    // every step, starting with the low bit of the odd modulus.
    let mut inv = 1u32;
    for _ in 0..5 {
        inv = inv.wrapping_mul(2u32.wrapping_sub(low.wrapping_mul(inv)));
    }
    let mut key = Vec::with_capacity(524);
    key.extend(64u32.to_le_bytes());
    key.extend(inv.wrapping_neg().to_le_bytes());
    key.extend(n);
    key.extend(little(rr)?);
    key.extend(65537u32.to_le_bytes());
    Some(format!("{} Parem\0", STANDARD.encode(key)).into_bytes())
}

// The only inputs here are the locally generated 2048-bit RSA key and
// fixed ASN.1 fields. The certificate is never added to a trust store.
fn der(tag: u8, value: &[u8]) -> Vec<u8> {
    let mut output = vec![tag];
    match value.len() {
        n @ 0..=127 => output.push(n as u8),
        n @ 128..=255 => output.extend([0x81, n as u8]),
        n => {
            output.push(0x82);
            output.extend((n as u16).to_be_bytes());
        }
    }
    output.extend(value);
    output
}

pub(super) fn certificate(public: &[u8], private: &[u8]) -> Option<Vec<u8>> {
    if public.len() > 512 {
        return None;
    }
    let pair = RsaKeyPair::from_pkcs8(private).ok()?;
    if pair.public().modulus_len() != 256 {
        return None;
    }
    let algorithm = der(
        0x30,
        &[
            0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 0x0b, 5, 0,
        ],
    );
    let name = der(
        0x30,
        &der(0x31, &der(0x30, b"\x06\x03\x55\x04\x03\x0c\x05Parem")),
    );
    let dates = der(
        0x30,
        &[der(0x17, b"250101000000Z"), der(0x17, b"491231235959Z")].concat(),
    );
    let body = der(
        0x30,
        &[
            der(0xa0, &der(2, &[2])),
            der(2, &[1]),
            algorithm.clone(),
            name.clone(),
            dates,
            name,
            public.to_vec(),
        ]
        .concat(),
    );
    let mut signature = [0; 257];
    pair.sign(
        &RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        &body,
        &mut signature[1..],
    )
    .ok()?;
    Some(der(0x30, &[body, algorithm, der(3, &signature)].concat()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_encoding_handles_sign_padding_and_modular_inverse() {
        let mut n = [0xffu8; 257];
        n[0] = 0;
        n[256] = 0xf1;
        let key = android_key(&n, &[0, 0x81, 1]).unwrap();
        let data = STANDARD
            .decode(key.strip_suffix(b" Parem\0").unwrap())
            .unwrap();
        assert_eq!(data.len(), 524);
        assert_eq!(data[0..4], 64u32.to_le_bytes());
        let inv = u32::from_le_bytes(data[4..8].try_into().unwrap());
        assert_eq!(inv.wrapping_mul(0xfffffff1), u32::MAX);
        assert_eq!(
            &data[8..264],
            n[1..].iter().copied().rev().collect::<Vec<_>>()
        );
        assert_eq!(&data[264..267], &[1, 0x81, 0]);
        assert_eq!(data[520..], 65537u32.to_le_bytes());
        assert!(android_key(&[1; 128], &[]).is_none());
        assert!(android_key(&[0x80; 256], &[]).is_none());
    }
    #[test]
    fn lengths_are_minimally_encoded() {
        assert_eq!(&der(3, &[1; 127])[..2], &[3, 127]);
        assert_eq!(&der(3, &[1; 128])[..3], &[3, 0x81, 128]);
        assert_eq!(&der(3, &[1; 257])[..4], &[3, 0x82, 1, 1]);
    }
}
