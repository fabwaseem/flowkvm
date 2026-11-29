//! `flowkvmd` — run the FlowKVM engine without the desktop UI.
//!
//! ```text
//! flowkvmd [--home DIR] [--role host|client] [--host ADDR] [--name NAME]
//!          [--start-pairing] [--pair CODE] [--json] [--interval SECS]
//! ```
//! Ctrl+C stops the engine cleanly (all remote input released).

#[cfg(not(windows))]
fn main() {
    eprintln!("flowkvmd currently supports Windows only");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    use flowkvm_core::{Engine, EngineEvent, EngineOptions};
    use flowkvm_protocol::Role;
    use std::time::Duration;

    let mut args = std::env::args().skip(1);
    let mut home = None;
    let mut role = None;
    let mut host = None;
    let mut name = None;
    let mut pair = None;
    let mut start_pairing = false;
    let mut json = false;
    let mut interval = 2u64;
    while let Some(a) = args.next() {
        let mut val = |n: &str| args.next().ok_or(format!("{n} needs a value"));
        match a.as_str() {
            "--home" => home = Some(std::path::PathBuf::from(val("--home")?)),
            "--role" => {
                role = Some(match val("--role")?.as_str() {
                    "host" => Role::Host,
                    "client" => Role::Client,
                    r => return Err(format!("unknown role {r}")),
                })
            }
            "--host" => host = Some(val("--host")?),
            "--name" => name = Some(val("--name")?),
            "--pair" => pair = Some(val("--pair")?),
            "--start-pairing" => start_pairing = true,
            "--json" => json = true,
            "--interval" => interval = val("--interval")?.parse().map_err(|_| "bad interval")?,
            "-h" | "--help" => {
                println!("flowkvmd [--home DIR] [--role host|client] [--host ADDR] [--name NAME] [--start-pairing] [--pair CODE] [--json] [--interval SECS]");
                return Ok(());
            }
            x => return Err(format!("unknown argument {x}")),
        }
    }
    if std::env::var_os("FLOWKVM_LOG_STDERR").is_none() {
        std::env::set_var("FLOWKVM_LOG_STDERR", "1");
    }
    let engine = Engine::start(EngineOptions::windows(home))?;
    let mut cfg = engine.config();
    if let Some(r) = role {
        cfg.role = r;
    }
    if let Some(h) = host {
        cfg.network.host_address = h;
    }
    if let Some(n) = name {
        cfg.machine_name = n;
    }
    engine.update_config(cfg)?;
    if start_pairing {
        let p = engine.start_pairing()?;
        println!(
            "Pairing code: {}  (valid {} s) — enter it on the client",
            p.code, p.expires_in_secs
        );
    }
    if let Some(code) = pair {
        engine.pair_with(&code, None)?;
    }

    let mut events = engine.subscribe();
    // Interactive commands on stdin (see `help`).
    let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut line = String::new();
        while stdin.read_line(&mut line).map(|n| n > 0).unwrap_or(false) {
            let _ = cmd_tx.send(line.trim().to_string());
            line.clear();
        }
    });
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async {
        let mut tick = tokio::time::interval(Duration::from_secs(interval.max(1)));
        loop {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => break,
                Some(line) = cmd_rx.recv() => {
                    if line == "quit" || line == "exit" {
                        break;
                    }
                    if let Err(e) = command(&engine, &line) {
                        println!("error: {e}");
                    }
                }
                ev = events.recv() => {
                    match ev {
                        Ok(EngineEvent::Status) | Err(_) => {}
                        Ok(e) => println!("event: {}", serde_json::to_string(&e).unwrap_or_default()),
                    }
                }
                _ = tick.tick() => {
                    let s = engine.status();
                    if json {
                        let d = engine.diagnostics();
                        println!("{}", serde_json::json!({"status": s, "diagnostics": d}));
                    } else {
                        let d = engine.diagnostics();
                        println!(
                            "[{:?}] {:?} {} | control: {} | rtt p50 {} us | capture→send p50 {} us | inject p50 {} us | {:.0} ev/s",
                            s.role, s.state, s.detail, s.control_owner,
                            d.network_rtt.p50_us, d.capture_to_send.p50_us, d.receive_to_inject.p50_us, d.events_per_sec
                        );
                    }
                }
            }
        }
    });
    println!("stopping…");
    engine.shutdown();
    Ok(())
}

/// `nearby` | `connect NAME share|receive` | `accept NAME [CODE]` | `decline NAME` | `status`
#[cfg(windows)]
fn command(engine: &flowkvm_core::Engine, line: &str) -> Result<(), String> {
    let mut parts = line.split_whitespace();
    let cmd = parts.next().unwrap_or_default();
    let s = engine.status();
    let find = |name: Option<&str>| -> Result<String, String> {
        let name = name.ok_or("which PC? (name or id)")?;
        s.nearby
            .iter()
            .find(|n| n.name.eq_ignore_ascii_case(name) || n.machine_id == name)
            .map(|n| n.machine_id.clone())
            .ok_or_else(|| format!("no PC named {name} on the network (try `nearby`)"))
    };
    match cmd {
        "" => {}
        "nearby" => {
            for n in &s.nearby {
                println!(
                    "{:<20} {:<15} {:?} {:?} online={} paired={} connected={}",
                    n.name, n.address, n.role, n.device, n.online, n.paired, n.connected
                );
            }
            for i in &s.invites {
                println!("invite from {}: {:?}", i.name, i.kind);
            }
        }
        "connect" => {
            let id = find(parts.next())?;
            let share = !matches!(parts.next(), Some("receive"));
            match engine.connect_device(&id, share)? {
                Some(p) => println!("Code: {} (enter it on the other PC)", p.code),
                None => println!("Request sent; accept it on the other PC"),
            }
        }
        "accept" => {
            let id = find(parts.next())?;
            if let Some(p) = engine.accept_invite(&id, parts.next())? {
                println!("Code: {} (enter it on the other PC)", p.code);
            } else {
                println!("Connecting…");
            }
        }
        "decline" => engine.decline_invite(&find(parts.next())?),
        "cancel" => engine.cancel_connect(),
        "status" => println!("{}", serde_json::to_string_pretty(&s).unwrap_or_default()),
        _ => println!("commands: nearby | connect NAME [share|receive] | accept NAME [CODE] | decline NAME | cancel | status | quit"),
    }
    Ok(())
}
