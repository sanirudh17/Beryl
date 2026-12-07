// SPDX-License-Identifier: AGPL-3.0-only
//! Beryl's serverless multiplayer sync engine (BUILD §9, DECISIONS D-060).
//!
//! - `protocol`: wire framing (`ProjectSync`, `PageSync`, `Awareness`, `Control`), peer roles,
//!   awareness snapshots and invite links (room key in URL fragment only).
//! - `crypto`: 256-bit room key → HKDF-SHA256 → XChaCha20-Poly1305 AEAD with random 24-byte
//!   nonces, authenticated headers and a sliding replay window per `(peer, epoch)`.
//! - `engine`: transport-agnostic `yrs::sync` state machine over `beryl_core::project::Project`,
//!   enforcing host-side view/comment/edit permissions, cycle/orphan repair, and peer awareness.

pub mod crypto;
pub mod engine;
pub mod protocol;

pub use crypto::{CryptoError, RoomCipher, RoomKey};
pub use engine::{DropReason, EngineError, Handled, Outbound, SyncEngine};
pub use protocol::{
    AgentAwareness, AwarenessState, ControlMsg, InviteLink, PeerInfo, Point, Role, Viewport,
    WireError, WireMsg,
};
