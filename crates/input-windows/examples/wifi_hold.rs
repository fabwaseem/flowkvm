//! Hold Wi-Fi low-latency (media streaming) mode for N seconds, then restore.
//! Used to A/B-test Wi-Fi latency: cargo run --example wifi_hold -- 70
#[cfg(windows)]
fn main() {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    match flowkvm_input_windows::WifiLowLatency::enable() {
        Some(g) => {
            println!("low-latency mode ON for {secs}s on {:?}", g.adapters());
            std::thread::sleep(std::time::Duration::from_secs(secs));
            drop(g);
            println!("restored");
        }
        None => println!("no connected Wi-Fi adapter"),
    }
}
#[cfg(not(windows))]
fn main() {}
