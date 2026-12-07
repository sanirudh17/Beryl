// SPDX-License-Identifier: AGPL-3.0-only
//! End-to-end room encryption & framing (BUILD §9, D-060):
//! - 256-bit room secret living only in the invite link's `#key=` fragment;
//! - HKDF-SHA256 derives a per-epoch 256-bit AEAD key (`info = "beryl-room-v1/aead/epoch=<n>"`);
//! - XChaCha20-Poly1305 with a fresh random 24-byte (192-bit) nonce per packet;
//! - Associated data authenticates `[magic, epoch, seq, sender_peer_id]`;
//! - 128-packet sliding replay window per `(sender_peer_id, epoch)`.
//!
//! Wire envelope:
//!   [magic: 2B "BR"][epoch: u32 BE][seq: u64 BE][nonce: 24B][sender_len: u8][sender utf8][ciphertext+tag]

use std::collections::HashMap;

use base64::Engine as _;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use sha2::Sha256;
use thiserror::Error;

const MAGIC: [u8; 2] = *b"BR";
const NONCE_LEN: usize = 24;
/// Fixed header before sender bytes: magic(2) + epoch(4) + seq(8) + nonce(24) + sender_len(1).
const HEADER_PREFIX_LEN: usize = 2 + 4 + 8 + NONCE_LEN + 1;
const REPLAY_WINDOW: u64 = 128;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CryptoError {
    #[error("random generator failed")]
    Rng,
    #[error("invalid room key encoding")]
    InvalidKey,
    #[error("invalid sender id")]
    InvalidSender,
    #[error("packet too short or malformed")]
    Malformed,
    #[error("unknown or stale key epoch {got} (current {expected})")]
    WrongEpoch { got: u32, expected: u32 },
    #[error("replayed or stale sequence number {0}")]
    Replay(u64),
    #[error("decryption failed (wrong key or tampered packet)")]
    DecryptFailed,
}

/// 256-bit room secret carried only in the invite link fragment (`#key=<base64url>`).
#[derive(Clone, PartialEq, Eq)]
pub struct RoomKey([u8; 32]);

impl std::fmt::Debug for RoomKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RoomKey([redacted])")
    }
}

impl RoomKey {
    pub fn generate() -> Result<Self, CryptoError> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| CryptoError::Rng)?;
        Ok(Self(bytes))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn to_base64url(&self) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(self.0)
    }

    pub fn from_base64url(s: &str) -> Result<Self, CryptoError> {
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(s.trim())
            .map_err(|_| CryptoError::InvalidKey)?;
        let arr: [u8; 32] = raw.try_into().map_err(|_| CryptoError::InvalidKey)?;
        Ok(Self(arr))
    }
}

/// Derives the 32-byte XChaCha20-Poly1305 subkey for `epoch` via HKDF-SHA256.
fn derive_aead_key(room_key: &RoomKey, epoch: u32) -> [u8; 32] {
    let hk = Hkdf::<Sha256>::new(Some(b"beryl-room-v1-salt"), room_key.as_bytes());
    let mut okm = [0u8; 32];
    let info = format!("beryl-room-v1/aead/epoch={epoch}");
    hk.expand(info.as_bytes(), &mut okm)
        .expect("32 bytes is valid HKDF-SHA256 output length");
    okm
}

/// Sliding 128-packet replay window (RFC 6479 style).
#[derive(Debug, Default, Clone)]
struct ReplayWindow {
    highest: u64,
    /// Bit `i` (0..128) is 1 if sequence `highest - i` has already been seen.
    bitmap: u128,
    seen_any: bool,
}

impl ReplayWindow {
    /// Checks whether `seq` is fresh without mutating state (call `commit` only after AEAD verifies!).
    fn check(&self, seq: u64) -> bool {
        if !self.seen_any {
            return true;
        }
        if seq > self.highest {
            return true;
        }
        let diff = self.highest - seq;
        if diff >= REPLAY_WINDOW {
            return false;
        }
        (self.bitmap & (1u128 << diff)) == 0
    }

    /// Marks `seq` as accepted after AEAD verification succeeds.
    fn commit(&mut self, seq: u64) {
        if !self.seen_any {
            self.seen_any = true;
            self.highest = seq;
            self.bitmap = 1;
            return;
        }
        if seq > self.highest {
            let shift = seq - self.highest;
            self.bitmap = if shift >= REPLAY_WINDOW {
                1
            } else {
                (self.bitmap << shift) | 1
            };
            self.highest = seq;
        } else {
            let diff = self.highest - seq;
            if diff < REPLAY_WINDOW {
                self.bitmap |= 1u128 << diff;
            }
        }
    }
}

/// Stateful per-room AEAD framer with sequence numbers, epoch rotation, and replay protection.
pub struct RoomCipher {
    local_peer: String,
    epoch: u32,
    cipher: XChaCha20Poly1305,
    next_seq: u64,
    /// Replay windows keyed by `(sender_peer_id, epoch)`.
    windows: HashMap<(String, u32), ReplayWindow>,
}

impl RoomCipher {
    pub fn new(local_peer: impl Into<String>, room_key: &RoomKey, epoch: u32) -> Result<Self, CryptoError> {
        let local_peer = local_peer.into();
        if local_peer.is_empty() || local_peer.len() > 128 {
            return Err(CryptoError::InvalidSender);
        }
        let subkey = derive_aead_key(room_key, epoch);
        let cipher = XChaCha20Poly1305::new((&subkey).into());
        Ok(Self {
            local_peer,
            epoch,
            cipher,
            next_seq: 1,
            windows: HashMap::new(),
        })
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    pub fn local_peer(&self) -> &str {
        &self.local_peer
    }

    /// Rotates to `new_epoch` with `new_key` (used on peer revocation). Old-epoch packets are
    /// rejected immediately afterwards.
    pub fn rotate(&mut self, new_key: &RoomKey, new_epoch: u32) {
        let subkey = derive_aead_key(new_key, new_epoch);
        self.cipher = XChaCha20Poly1305::new((&subkey).into());
        self.epoch = new_epoch;
        self.next_seq = 1;
        self.windows.retain(|(_, ep), _| *ep >= new_epoch);
    }

    /// Encrypts `plaintext` into a self-contained authenticated wire packet.
    pub fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1).max(1);

        let mut nonce_bytes = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes).map_err(|_| CryptoError::Rng)?;
        let nonce = XNonce::from_slice(&nonce_bytes);

        let sender = self.local_peer.as_bytes();
        let aad = build_aad(self.epoch, seq, sender);
        let ciphertext = self
            .cipher
            .encrypt(nonce, Payload { msg: plaintext, aad: &aad })
            .map_err(|_| CryptoError::DecryptFailed)?;

        let mut out = Vec::with_capacity(HEADER_PREFIX_LEN + sender.len() + ciphertext.len());
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&self.epoch.to_be_bytes());
        out.extend_from_slice(&seq.to_be_bytes());
        out.extend_from_slice(&nonce_bytes);
        out.push(sender.len() as u8);
        out.extend_from_slice(sender);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Verifies header, epoch, replay window and AEAD tag, returning `(sender_peer_id, plaintext)`.
    pub fn open(&mut self, packet: &[u8]) -> Result<(String, Vec<u8>), CryptoError> {
        if packet.len() < HEADER_PREFIX_LEN + 16 {
            return Err(CryptoError::Malformed);
        }
        if packet[0..2] != MAGIC {
            return Err(CryptoError::Malformed);
        }
        let epoch = u32::from_be_bytes([packet[2], packet[3], packet[4], packet[5]]);
        if epoch != self.epoch {
            return Err(CryptoError::WrongEpoch {
                got: epoch,
                expected: self.epoch,
            });
        }
        let seq = u64::from_be_bytes([
            packet[6], packet[7], packet[8], packet[9], packet[10], packet[11], packet[12],
            packet[13],
        ]);
        let nonce = XNonce::from_slice(&packet[14..14 + NONCE_LEN]);
        let sender_len = packet[14 + NONCE_LEN] as usize;
        if sender_len == 0 || sender_len > 128 || packet.len() < HEADER_PREFIX_LEN + sender_len + 16
        {
            return Err(CryptoError::Malformed);
        }
        let sender_bytes = &packet[HEADER_PREFIX_LEN..HEADER_PREFIX_LEN + sender_len];
        let sender = std::str::from_utf8(sender_bytes)
            .map_err(|_| CryptoError::Malformed)?
            .to_owned();
        let ciphertext = &packet[HEADER_PREFIX_LEN + sender_len..];

        // Check replay BEFORE committing, and only commit AFTER AEAD authentication passes so
        // an attacker with spoofed packets cannot advance our replay window!
        let key = (sender.clone(), epoch);
        if let Some(win) = self.windows.get(&key)
            && !win.check(seq)
        {
            return Err(CryptoError::Replay(seq));
        }

        let aad = build_aad(epoch, seq, sender_bytes);
        let plaintext = self
            .cipher
            .decrypt(nonce, Payload { msg: ciphertext, aad: &aad })
            .map_err(|_| CryptoError::DecryptFailed)?;

        self.windows.entry(key).or_default().commit(seq);
        Ok((sender, plaintext))
    }
}

fn build_aad(epoch: u32, seq: u64, sender: &[u8]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(2 + 4 + 8 + sender.len());
    aad.extend_from_slice(&MAGIC);
    aad.extend_from_slice(&epoch.to_be_bytes());
    aad.extend_from_slice(&seq.to_be_bytes());
    aad.extend_from_slice(sender);
    aad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_round_trip_and_key_fragment() {
        let key = RoomKey::generate().unwrap();
        let encoded = key.to_base64url();
        assert_eq!(RoomKey::from_base64url(&encoded).unwrap(), key);

        let mut alice = RoomCipher::new("peer-alice", &key, 0).unwrap();
        let mut bob = RoomCipher::new("peer-bob", &key, 0).unwrap();
        let pkt = alice.seal(b"hello beryl room").unwrap();
        let (sender, plain) = bob.open(&pkt).unwrap();
        assert_eq!(sender, "peer-alice");
        assert_eq!(plain, b"hello beryl room");
    }

    #[test]
    fn wrong_key_and_tampering_are_rejected() {
        let key_a = RoomKey::generate().unwrap();
        let key_b = RoomKey::generate().unwrap();
        let mut alice = RoomCipher::new("peer-alice", &key_a, 0).unwrap();
        let mut mallory = RoomCipher::new("peer-mallory", &key_b, 0).unwrap();
        let mut bob = RoomCipher::new("peer-bob", &key_a, 0).unwrap();

        let pkt = alice.seal(b"secret canvas update").unwrap();
        assert_eq!(mallory.open(&pkt), Err(CryptoError::DecryptFailed));

        // Tamper every section: epoch, seq, nonce, sender byte, ciphertext, Poly1305 tag.
        for idx in [2, 13, 20, HEADER_PREFIX_LEN, pkt.len() - 10, pkt.len() - 1] {
            let mut bad = pkt.clone();
            bad[idx] ^= 0x01;
            assert!(bob.open(&bad).is_err(), "tamper at byte {idx} must fail");
        }
        // Legitimate packet still opens because tampered packets did NOT advance replay window!
        assert_eq!(bob.open(&pkt).unwrap().1, b"secret canvas update");
    }

    #[test]
    fn replay_window_allows_reordering_and_rejects_duplicates_and_old_packets() {
        let key = RoomKey::generate().unwrap();
        let mut alice = RoomCipher::new("peer-alice", &key, 0).unwrap();
        let mut bob = RoomCipher::new("peer-bob", &key, 0).unwrap();

        let mut packets = Vec::new();
        for i in 1..=140 {
            packets.push(alice.seal(format!("msg-{i}").as_bytes()).unwrap());
        }

        // Deliver out of order: 5, 3, 4, 2, 1 -> all succeed.
        for idx in [4usize, 2, 3, 1, 0] {
            assert!(bob.open(&packets[idx]).is_ok());
        }
        // Exact replay of #3 -> rejected!
        assert_eq!(bob.open(&packets[2]), Err(CryptoError::Replay(3)));
        // Exact replay of #5 -> rejected!
        assert_eq!(bob.open(&packets[4]), Err(CryptoError::Replay(5)));

        // Advance past window (seq 140) -> seq 6 is now >128 behind and rejected!
        assert!(bob.open(&packets[139]).is_ok());
        assert_eq!(bob.open(&packets[5]), Err(CryptoError::Replay(6)));
        // Seq 130 is inside window (140 - 130 = 10 < 128) -> accepted once, then rejected on replay.
        assert!(bob.open(&packets[129]).is_ok());
        assert_eq!(bob.open(&packets[129]), Err(CryptoError::Replay(130)));
    }

    #[test]
    fn key_rotation_locks_out_old_epoch_and_old_key() {
        let key0 = RoomKey::generate().unwrap();
        let key1 = RoomKey::generate().unwrap();
        let mut alice = RoomCipher::new("peer-alice", &key0, 0).unwrap();
        let mut bob = RoomCipher::new("peer-bob", &key0, 0).unwrap();
        let mut revoked = RoomCipher::new("peer-evan", &key0, 0).unwrap();

        let p0 = alice.seal(b"before").unwrap();
        assert_eq!(bob.open(&p0).unwrap().1, b"before");

        // Host rotates both Alice and Bob to epoch 1 with key1.
        alice.rotate(&key1, 1);
        bob.rotate(&key1, 1);

        let p1 = alice.seal(b"after").unwrap();
        assert_eq!(bob.open(&p1).unwrap().1, b"after");

        // Revoked peer cannot read epoch 1 or inject epoch 0 packets into Bob.
        assert!(matches!(
            revoked.open(&p1),
            Err(CryptoError::WrongEpoch { got: 1, expected: 0 })
        ));
        let stale = revoked.seal(b"sneak").unwrap();
        assert!(matches!(
            bob.open(&stale),
            Err(CryptoError::WrongEpoch { got: 0, expected: 1 })
        ));
    }
}
