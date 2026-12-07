// SPDX-License-Identifier: AGPL-3.0-only
//! Optional self-hostable `beryl-relay` binary for WebRTC room signalling (BUILD §9).

use std::net::SocketAddr;

use beryl_relay::{RelayState, router};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let bind = std::env::args()
        .skip_while(|a| a != "--bind")
        .nth(1)
        .or_else(|| std::env::var("BERYL_RELAY_BIND").ok())
        .unwrap_or_else(|| "0.0.0.0:8787".into());
    let addr: SocketAddr = bind.parse().expect("valid bind address (e.g. 0.0.0.0:8787)");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind relay listener");
    tracing::info!(%addr, "beryl-relay listening (SDP/ICE signalling only; zero keys or content)");
    axum::serve(listener, router(RelayState::default()))
        .await
        .expect("serve beryl-relay");
}
