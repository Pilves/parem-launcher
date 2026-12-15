//! Android's SPAKE2 exchange, with its Ed25519 cofactor convention and
//! length-prefixed transcript. Authentication binds the user-entered code
//! to this one TLS channel. No reusable verifier or key goes to disk.
use curve25519_dalek::{
    edwards::{CompressedEdwardsY, EdwardsPoint},
    scalar::Scalar,
    traits::IsIdentity,
};
use ring::{
    aead, digest, hkdf,
    rand::{SecureRandom, SystemRandom},
};
use zeroize::Zeroizing;

const CLIENT: &[u8] = b"adb pair client\0";
const SERVER: &[u8] = b"adb pair server\0";
const INFO: &[u8] = b"adb pairing_auth aes-128-gcm key";

// BoringSSL spake25519.cc mask points, compressed Edwards y.
const M: [u8; 32] = [
    0x5a, 0xda, 0x7e, 0x4b, 0xf6, 0xdd, 0xd9, 0xad, 0xb6, 0x62, 0x6d, 0x32, 0x13, 0x1c, 0x6b, 0x5c,
    0x51, 0xa1, 0xe3, 0x47, 0xa3, 0x47, 0x8f, 0x53, 0xcf, 0xcf, 0x44, 0x1b, 0x88, 0xee, 0xd1, 0x2e,
];
const N: [u8; 32] = [
    0x10, 0xe3, 0xdf, 0x0a, 0xe3, 0x7d, 0x8e, 0x7a, 0x99, 0xb5, 0xfe, 0x74, 0xb4, 0x46, 0x72, 0x10,
    0x3d, 0xbd, 0xdc, 0xbd, 0x06, 0xaf, 0x68, 0x0d, 0x71, 0x32, 0x9a, 0x11, 0x69, 0x3b, 0xc7, 0x78,
];

pub(super) struct Exchange {
    x: Zeroizing<Scalar>,
    hash: Zeroizing<[u8; 64]>,
    peer_mask: Zeroizing<EdwardsPoint>,
    pub message: [u8; 32],
}

impl Exchange {
    pub fn new(code: &[u8; 6], exporter: &[u8; 64]) -> Option<Self> {
        let mut random = Zeroizing::new([0u8; 64]);
        SystemRandom::new().fill(&mut *random).ok()?;
        let mut bound = Zeroizing::new([0u8; 70]);
        bound[..6].copy_from_slice(code);
        bound[6..].copy_from_slice(exporter);
        Self::begin(&random, &*bound)
    }

    fn begin(private: &[u8; 64], password: &[u8]) -> Option<Self> {
        let x = Zeroizing::new(Scalar::from_bytes_mod_order_wide(private));
        if *x == Scalar::ZERO {
            return None;
        }
        let hash = Zeroizing::new(
            digest::digest(&digest::SHA512, password)
                .as_ref()
                .try_into()
                .ok()?,
        );
        // BoringSSL adds multiples of the subgroup order to make w divisible
        // by eight. Multiplying 8M by w/8 in the prime-order subgroup gives
        // the same point, including when M has a torsion component.
        let eighth =
            Zeroizing::new(Scalar::from_bytes_mod_order_wide(&hash) * Scalar::from(8u8).invert());
        let mask =
            |point| Some(CompressedEdwardsY(point).decompress()?.mul_by_cofactor() * *eighth);
        let local = EdwardsPoint::mul_base(&x).mul_by_cofactor() + mask(M)?;
        Some(Self {
            x,
            hash,
            peer_mask: Zeroizing::new(mask(N)?),
            message: local.compress().to_bytes(),
        })
    }

    fn transcript(
        self,
        peer: [u8; 32],
        client: &[u8],
        server: &[u8],
    ) -> Option<Zeroizing<[u8; 64]>> {
        let encoded = CompressedEdwardsY(peer);
        let point = encoded.decompress()?;
        if point.compress() != encoded {
            return None;
        }
        let shared = Zeroizing::new((point - *self.peer_mask).mul_by_cofactor() * *self.x);
        if shared.is_identity() {
            return None;
        }
        let secret = Zeroizing::new(shared.compress().to_bytes());
        let mut context = digest::Context::new(&digest::SHA512);
        for item in [client, server, &self.message, &peer, &*secret, &*self.hash] {
            context.update(&(item.len() as u64).to_le_bytes());
            context.update(item);
        }
        Some(Zeroizing::new(context.finish().as_ref().try_into().ok()?))
    }

    pub fn finish(self, peer: [u8; 32]) -> Option<PeerInfo> {
        let secret = self.transcript(peer, CLIENT, SERVER)?;
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &[]).extract(&*secret);
        let okm = prk.expand(&[INFO], &aead::AES_128_GCM).ok()?;
        Some(PeerInfo(aead::LessSafeKey::new(okm.into())))
    }
}

// The pairing protocol has one record in each direction, both at counter 0.
// Consume each state exactly once, and require the device record type on reply.
pub(super) struct PeerInfo(aead::LessSafeKey);
pub(super) struct Reply(aead::LessSafeKey);
pub(super) const SIZE: usize = 8192;
impl PeerInfo {
    pub fn seal(self, public: &[u8]) -> Option<(Vec<u8>, Reply)> {
        if public.is_empty() || public.len() >= SIZE {
            return None;
        }
        let mut record = vec![0u8; SIZE];
        record[1..=public.len()].copy_from_slice(public);
        self.0
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key([0; 12]),
                aead::Aad::empty(),
                &mut record,
            )
            .ok()?;
        Some((record, Reply(self.0)))
    }
}
impl Reply {
    pub fn accepts(self, record: &mut [u8]) -> bool {
        self.0
            .open_in_place(
                aead::Nonce::assume_unique_for_key([0; 12]),
                aead::Aad::empty(),
                record,
            )
            .is_ok_and(|plain| plain.len() == SIZE && plain[0] == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bytes<const N: usize>(s: &str) -> [u8; N] {
        assert_eq!(s.len(), N * 2);
        std::array::from_fn(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
    }

    // Same deterministic BoringSSL oracle vectors as Kotlin's testFull/Spake2Test.kt.
    #[test]
    fn matches_android_pairing_names_and_transcript() {
        let mut fixed = [0; 64];
        fixed[0] = 1;
        let client = Exchange::begin(&fixed, b"515109").unwrap();
        assert_eq!(
            client.message,
            bytes("1876811ed2c78beb885abcfeee9174e822e056d67474d7f924e5c019d087dc71")
        );
        let peer = bytes("e814a51e5e1032ce32bd9e47f74fb58a42f02b61b355e062a36836dbd8de35c5");
        assert_eq!(
            *client.transcript(peer, CLIENT, SERVER).unwrap(),
            bytes(
                "5c1a3ba6d4176e4f1cce1b33d22d10ea5c94078c35d6adde6b01365f0df35d1f50b7a5ad6910bfc17295e5d1969e502a6141cdc5c7e2cc99b238d786c9275865"
            )
        );
    }

    #[test]
    fn rejects_zero_secret_and_invalid_points() {
        assert!(Exchange::begin(&[0; 64], b"").is_none());
        let client = Exchange::begin(&[9; 64], b"test").unwrap();
        let mask = client.peer_mask.compress().to_bytes();
        assert!(client.finish(mask).is_none());
        assert!(
            Exchange::begin(&[9; 64], b"test")
                .unwrap()
                .finish([0xff; 32])
                .is_none()
        );
    }

    #[test]
    fn rejects_reflected_packets_and_bad_tags() {
        let keys = || {
            PeerInfo(aead::LessSafeKey::new(
                aead::UnboundKey::new(&aead::AES_128_GCM, &[0x11; 16]).unwrap(),
            ))
        };
        let (mut client, reply) = keys().seal(b"public key").unwrap();
        assert_eq!(client.len(), SIZE + 16);
        assert!(!reply.accepts(&mut client));
        let mut device = vec![0u8; SIZE];
        device[0] = 1;
        keys()
            .0
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key([0; 12]),
                aead::Aad::empty(),
                &mut device,
            )
            .unwrap();
        assert!(Reply(keys().0).accepts(&mut device.clone()));
        device[1] ^= 1;
        assert!(!Reply(keys().0).accepts(&mut device));
    }
}
