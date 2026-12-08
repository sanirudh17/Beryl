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
use std::time::{Duration, Instant};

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

/// A packet opened by [`RoomCipher::open`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub sender: String,
    pub plaintext: Vec<u8>,
    /// True when the packet was sealed under the previous epoch, accepted only during the
    /// post-rotation grace window (see [`RoomCipher::rotate_with_grace`]). Callers must accept such
    /// packets only from transports that were already authenticated before the rotation.
    pub previous_epoch: bool,
}

/// Stateful per-room AEAD framer with sequence numbers, epoch rotation, and replay protection.
pub struct RoomCipher {
    local_peer: String,
    epoch: u32,
    cipher: XChaCha20Poly1305,
    next_seq: u64,
    /// Replay windows keyed by `(sender_peer_id, epoch)`.
    windows: HashMap<(String, u32), ReplayWindow>,
    /// The previous epoch's cipher, kept until the deadline so in-flight packets that remaining
    /// peers sealed before they saw `KeyRotate` are not lost.
    previous: Option<(u32, XChaCha20Poly1305, Instant)>,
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
            previous: None,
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
        self.rotate_with_grace(new_key, new_epoch, Duration::ZERO);
    }

    /// Rotates like [`Self::rotate`], but keeps opening packets of the old epoch for `grace`
    /// (flagged [`Opened::previous_epoch`]), so updates already in flight are not dropped.
    pub fn rotate_with_grace(&mut self, new_key: &RoomKey, new_epoch: u32, grace: Duration) {
        let subkey = derive_aead_key(new_key, new_epoch);
        let old = std::mem::replace(&mut self.cipher, XChaCha20Poly1305::new((&subkey).into()));
        let old_epoch = self.epoch;
        self.previous = (!grace.is_zero()).then(|| (old_epoch, old, Instant::now() + grace));
        self.epoch = new_epoch;
        self.next_seq = 1;
        let keep_from = if self.previous.is_some() { old_epoch } else { new_epoch };
        self.windows.retain(|(_, ep), _| *ep >= keep_from);
    }

    /// Ends the post-rotation grace window early.
    pub fn drop_previous_epoch(&mut self) {
        if let Some((old, _, _)) = self.previous.take() {
            self.windows.retain(|(_, ep), _| *ep != old);
        }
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
    /// Packets of the previous epoch are refused here; see [`Self::open_any`].
    pub fn open(&mut self, packet: &[u8]) -> Result<(String, Vec<u8>), CryptoError> {
        let o = self.open_any(packet)?;
        if o.previous_epoch {
            return Err(CryptoError::WrongEpoch {
                got: self.previous_epoch().unwrap_or(self.epoch),
                expected: self.epoch,
            });
        }
        Ok((o.sender, o.plaintext))
    }

    fn previous_epoch(&self) -> Option<u32> {
        self.previous.as_ref().map(|(e, _, _)| *e)
    }

    /// Like [`Self::open`], but also opens previous-epoch packets during the grace window.
    pub fn open_any(&mut self, packet: &[u8]) -> Result<Opened, CryptoError> {
        if packet.len() < HEADER_PREFIX_LEN + 16 {
            return Err(CryptoError::Malformed);
        }
        if packet[0..2] != MAGIC {
            return Err(CryptoError::Malformed);
        }
        let epoch = u32::from_be_bytes([packet[2], packet[3], packet[4], packet[5]]);
        if let Some((_, _, until)) = &self.previous
            && Instant::now() >= *until
        {
            self.drop_previous_epoch();
        }
        let previous_epoch = epoch != self.epoch && self.previous_epoch() == Some(epoch);
        if epoch != self.epoch && !previous_epoch {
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
        let cipher = match &self.previous {
            Some((_, old, _)) if previous_epoch => old,
            _ => &self.cipher,
        };
        let plaintext = cipher
            .decrypt(nonce, Payload { msg: ciphertext, aad: &aad })
            .map_err(|_| CryptoError::DecryptFailed)?;

        self.windows.entry(key).or_default().commit(seq);
        Ok(Opened {
            sender,
            plaintext,
            previous_epoch,
        })
    }
}

/// Host-only secret that mints per-role invite grants (review fix D-155).
///
/// The room key is shared by every guest, so anything derived from it could be forged by any
/// guest. Grants are therefore derived from a second secret that never leaves the host: an
/// invite carries `grant=<token>` in its fragment, and the host admits a guest with the role
/// whose token matches, whatever role the guest asks for.
#[derive(Clone)]
pub struct GrantSecret([u8; 32]);

impl std::fmt::Debug for GrantSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GrantSecret([redacted])")
    }
}

impl GrantSecret {
    pub fn generate() -> Result<Self, CryptoError> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| CryptoError::Rng)?;
        Ok(Self(bytes))
    }

    /// The base64url grant token for `role` in `room_id` (128-bit HKDF-SHA256 PRF output).
    pub fn token(&self, room_id: &str, role: &str) -> String {
        let hk = Hkdf::<Sha256>::new(Some(b"beryl-room-v1-grant"), &self.0);
        let mut okm = [0u8; 16];
        let info = format!("beryl-room-v1/grant/{room_id}/{role}");
        hk.expand(info.as_bytes(), &mut okm)
            .expect("16 bytes is valid HKDF-SHA256 output length");
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(okm)
    }

    /// Which of `roles` the presented `token` grants, compared in constant time.
    pub fn verify<'a>(&self, room_id: &str, token: &str, roles: &[&'a str]) -> Option<&'a str> {
        let mut found = None;
        for role in roles {
            if ct_eq(self.token(room_id, role).as_bytes(), token.trim().as_bytes()) {
                found = Some(*role);
            }
        }
        found
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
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

    #[test]
    fn grant_tokens_are_role_specific_and_unforgeable_without_the_host_secret() {
        let host = GrantSecret::generate().unwrap();
        let other = GrantSecret::generate().unwrap();
        let roles = ["edit", "comment", "view"];
        let view = host.token("rm-1", "view");
        assert_eq!(host.verify("rm-1", &view, &roles), Some("view"));
        assert_eq!(host.verify("rm-1", &host.token("rm-1", "edit"), &roles), Some("edit"));
        // Another room, another secret, or a tampered token grants nothing.
        assert_eq!(host.verify("rm-2", &view, &roles), None);
        assert_eq!(host.verify("rm-1", &other.token("rm-1", "edit"), &roles), None);
        assert_eq!(host.verify("rm-1", "", &roles), None);
        let mut bad = view.clone().into_bytes();
        bad[0] = if bad[0] == b'A' { b'B' } else { b'A' };
        assert_eq!(host.verify("rm-1", std::str::from_utf8(&bad).unwrap(), &roles), None);
        assert_ne!(view, host.token("rm-1", "edit"));
    }

    /// Review fix (D-155): an update a remaining peer sealed just before it saw `KeyRotate`
    /// is still opened during the grace window (flagged as previous-epoch), never afterwards,
    /// and the plain `open` keeps refusing it.
    #[test]
    fn rotation_grace_window_opens_in_flight_previous_epoch_packets() {
        let key0 = RoomKey::generate().unwrap();
        let key1 = RoomKey::generate().unwrap();
        let mut host = RoomCipher::new("peer-host", &key0, 0).unwrap();
        let mut alice = RoomCipher::new("peer-alice", &key0, 0).unwrap();

        let in_flight = alice.seal(b"edit sent before KeyRotate").unwrap();
        let in_flight_2 = alice.seal(b"second").unwrap();
        host.rotate_with_grace(&key1, 1, Duration::from_secs(30));

        assert!(matches!(host.open(&in_flight_2), Err(CryptoError::WrongEpoch { .. })));
        let o = host.open_any(&in_flight).unwrap();
        assert!(o.previous_epoch);
        assert_eq!(o.plaintext, b"edit sent before KeyRotate");
        // Replay protection still holds for the previous epoch.
        assert_eq!(host.open_any(&in_flight), Err(CryptoError::Replay(1)));

        // New-epoch traffic opens normally.
        alice.rotate(&key1, 1);
        let fresh = alice.seal(b"after").unwrap();
        assert!(!host.open_any(&fresh).unwrap().previous_epoch);

        // Once the grace window ends, the previous epoch is gone.
        let late = {
            let mut a0 = RoomCipher::new("peer-alice2", &key0, 0).unwrap();
            a0.seal(b"late").unwrap()
        };
        host.drop_previous_epoch();
        assert!(matches!(host.open_any(&late), Err(CryptoError::WrongEpoch { got: 0, expected: 1 })));

        // A zero grace behaves exactly like `rotate`.
        let mut h2 = RoomCipher::new("peer-host", &key0, 0).unwrap();
        let mut b0 = RoomCipher::new("peer-bob", &key0, 0).unwrap();
        let pkt = b0.seal(b"x").unwrap();
        h2.rotate_with_grace(&key1, 1, Duration::ZERO);
        assert!(h2.open_any(&pkt).is_err());
    }
}
