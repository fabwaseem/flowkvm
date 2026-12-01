//! FlowKVM relay server.
//!
//! Joins two of your PCs that can't reach each other directly (different networks, routers
//! that refuse incoming connections). Each PC connects out to the relay; the relay pairs them
//! by a room only those two PCs can compute and copies bytes between them. Their connection
//! stays end-to-end encrypted: the relay sees only ciphertext.
//!
//! ```text
//! flowkvm-relay [--listen 0.0.0.0:47900] [--token SECRET] [--max-wait-minutes 15]
//! ```
//!
//! The token can also come from the `FLOWKVM_RELAY_TOKEN` environment variable. Give the same
//! token to the PCs (Settings → Network → Relay).

use flowkvm_networking::relay::{serve, RelayOptions, RELAY_PORT};
use std::time::Duration;

fn usage() -> ! {
    eprintln!(
        "usage: flowkvm-relay [--listen ADDR:PORT] [--token SECRET] [--max-wait-minutes N]\n\
         default listen address: 0.0.0.0:{RELAY_PORT}; token also from FLOWKVM_RELAY_TOKEN"
    );
    std::process::exit(2)
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let mut listen = format!("0.0.0.0:{RELAY_PORT}");
    let mut opts = RelayOptions {
        token: std::env::var("FLOWKVM_RELAY_TOKEN").unwrap_or_default(),
        ..Default::default()
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--listen" => listen = args.next().unwrap_or_else(|| usage()),
            "--token" => opts.token = args.next().unwrap_or_else(|| usage()),
            "--max-wait-minutes" => {
                let m: u64 = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| usage());
                opts.max_wait = Duration::from_secs(m.max(1) * 60);
            }
            "-h" | "--help" => usage(),
            _ => usage(),
        }
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    rt.block_on(async move {
        let listener = match tokio::net::TcpListener::bind(&listen).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("can't listen on {listen}: {e}");
                std::process::exit(1);
            }
        };
        tracing::info!(
            %listen,
            token = if opts.token.is_empty() { "none (anyone may use this relay)" } else { "required" },
            "FlowKVM relay running"
        );
        serve(listener, opts).await;
    });
}
