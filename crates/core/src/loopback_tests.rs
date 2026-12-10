//! End-to-end tests over real TCP + TLS 1.3 on 127.0.0.1 using [`crate::harness`]: pairing,
//! authentication, routing, injection, abrupt disconnect recovery and automatic reconnection.

use crate::harness::{wait_until, Harness, HarnessOptions};
use crate::status::ConnState;
use crate::sync::Control;
use flowkvm_input_windows::{RawKey, RawMouse};
use flowkvm_protocol::{InputEvent, MouseButton};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

const T: Duration = Duration::from_secs(10);

fn key(vk: u16, scan: u16, up: bool) -> RawKey {
    RawKey {
        vk,
        scan,
        extended: false,
        up,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pair_route_inject_disconnect_release_reconnect() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    assert_eq!(h.host_store.peers().len(), 1);
    assert_eq!(h.client_store.peers().len(), 1);
    assert!(h.client.pending_pair.lock().is_none());
    assert_eq!(
        h.host.layout_view()[1].x,
        2560,
        "laptop placed right of the host"
    );

    h.enter_remote().unwrap();
    assert_eq!(h.park(), (1280, 720), "host cursor parked");
    {
        let mut r = h.router.0.lock();
        r.on_mouse(RawMouse::Move {
            x: 1280 + 30,
            y: 720 + 10,
        });
        assert!(r.on_win_key(key(0xA2, 0x1D, false)));
        assert!(r.on_win_key(key(0x41, 0x1E, false)));
        assert!(r.on_mouse(RawMouse::Button {
            button: MouseButton::Right,
            down: true,
            x: 0,
            y: 0
        }));
    }
    wait_until("held input injected", T, || {
        let p = h.sink.pressed();
        p.held_key_count() == 2 && p.held_button_count() == 1
    })
    .await
    .unwrap();
    assert!(h
        .sink
        .events
        .lock()
        .iter()
        .any(|(_, e)| matches!(e, InputEvent::Move(m) if m.x == 31 && m.y == 730)));
    wait_until("rtt sample", T, || {
        h.host
            .hub
            .sessions
            .read()
            .first()
            .is_some_and(|s| s.rtt.percentiles().samples > 0)
    })
    .await
    .unwrap();
    assert!(h.host.hub.diag.capture_to_send.percentiles().samples >= 3);

    // Abrupt host-side connection loss with keys and a button held.
    let first_session = h.client.hub.sessions.read()[0].session_id;
    h.client.paused.store(true, Relaxed); // observe the host side before reconnect
    h.kill_connections();
    wait_until("client released everything", T, || {
        h.sink.pressed().is_empty()
    })
    .await
    .unwrap();
    {
        // The aborted task never ran its cleanup; the router must notice the dead queue and
        // give the host its input back instead of swallowing it.
        let mut r = h.router.0.lock();
        assert!(
            !r.on_mouse(RawMouse::Move { x: 1300, y: 720 }),
            "input flows locally again"
        );
        assert_eq!(r.owner(), 0);
    }

    // Automatic reconnect with a new session.
    h.client.paused.store(false, Relaxed);
    h.client.kick.notify_one();
    wait_until("reconnected", T, || {
        h.client.hub.conn.read().state == ConnState::Connected
            && h.client
                .hub
                .sessions
                .read()
                .first()
                .is_some_and(|s| s.session_id != first_session)
    })
    .await
    .unwrap();
    assert!(h.client.hub.diag.reconnects.get() >= 1);
    assert!(h.sink.pressed().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn emergency_hotkey_releases_client_input() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    h.enter_remote().unwrap();
    h.router.0.lock().on_win_key(key(0x41, 0x1E, false));
    wait_until("A held", T, || h.sink.pressed().held_key_count() == 1)
        .await
        .unwrap();
    {
        let mut r = h.router.0.lock();
        r.on_win_key(key(0xA2, 0x1D, false));
        r.on_win_key(key(0xA4, 0x38, false));
        r.on_win_key(key(0xA0, 0x2A, false));
        assert!(r.on_win_key(key(0x7B, 0x58, false)), "hotkey swallowed");
        assert_eq!(r.owner(), 0);
    }
    wait_until("emergency release reached client", T, || {
        h.sink.pressed().is_empty()
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipboard_roundtrip_without_echo() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    crate::host::on_local_clipboard(&h.host, "from host".into(), None);
    wait_until("client clipboard", T, || {
        h.client.platform.clipboard_read(1000).as_deref() == Some("from host")
    })
    .await
    .unwrap();
    // The client's own change notification for that text must not echo back.
    assert!(h
        .client
        .clipboard
        .local_changed(&*h.client.platform, 1000)
        .is_none());
    h.client.platform.clipboard_write("from laptop".into());
    let t = h
        .client
        .clipboard
        .local_changed(&*h.client.platform, 1000)
        .unwrap();
    h.client.send_control(Control::Clipboard(t, None));
    wait_until("host clipboard", T, || {
        h.host.platform.clipboard_read(1000).as_deref() == Some("from laptop")
    })
    .await
    .unwrap();
}

/// Forgetting a PC on one side removes the pairing on the other too, so the other side does
/// not keep reconnecting (and the host does not keep reporting "unpaired device").
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn forgetting_on_the_host_unpairs_the_client() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_until("connected", T, || {
        h.client.hub.conn.read().state == ConnState::Connected
    })
    .await
    .unwrap();
    let client_id = h.client_store.machine_id;
    h.host_store.remove_peer(&client_id).unwrap();
    h.host.broadcast(Control::Disconnect(
        flowkvm_protocol::DisconnectReason::Unpaired,
    ));
    wait_until("client dropped the pairing", T, || {
        h.client_store.peers().is_empty()
    })
    .await
    .unwrap();
    assert!(h.host_store.peers().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn client_drops_a_host_that_no_longer_knows_it() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_until("connected", T, || {
        h.client.hub.conn.read().state == ConnState::Connected
    })
    .await
    .unwrap();
    // The host forgets the client while it is offline (no Disconnect message reaches it).
    let client_id = h.client_store.machine_id;
    h.host_store.remove_peer(&client_id).unwrap();
    h.kill_connections();
    wait_until("client dropped the pairing after the refusal", T, || {
        h.client_store.peers().is_empty()
    })
    .await
    .unwrap();
    assert_ne!(h.client.hub.conn.read().state, ConnState::Error);
}

async fn wait_links(h: &Harness) {
    wait_until("transfer links", T, || {
        h.host.transfers.link_count() > 0 && h.client.transfers.link_count() > 0
    })
    .await
    .unwrap();
}

/// A picture copied on the host arrives on the client's clipboard over the transfer
/// connection, with the text that was copied alongside it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn picture_reaches_the_other_clipboard() {
    use flowkvm_input_windows::ClipboardContent;
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_links(&h).await;
    let png: Vec<u8> = (0..700_000u32).map(|i| (i * 31 % 251) as u8).collect(); // > 2 chunks
    let sent = ClipboardContent::Image {
        png: png.clone(),
        text: Some("cell A1".into()),
    };
    let t = h.host.transfers.clone();
    let c = sent.clone();
    tokio::task::spawn_blocking(move || t.share_local(c))
        .await
        .unwrap();
    wait_until("picture on the client clipboard", T, || {
        h.client_fake.rich.lock().as_ref() == Some(&sent)
    })
    .await
    .unwrap();
    // The sender's view ends as done; the receiver keeps no copy of a picture on disk.
    wait_until("sender done", T, || {
        h.host
            .transfers
            .views()
            .first()
            .is_some_and(|v| v.state == crate::transfer::TransferState::Done)
    })
    .await
    .unwrap();
}

/// Copied files and folders arrive intact (names, nesting, bytes, empty files and folders) and
/// the receiving clipboard points at the received copies.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn files_and_folders_arrive_intact() {
    use flowkvm_input_windows::ClipboardContent;
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_links(&h).await;
    let src = std::env::temp_dir().join(format!("flowkvm-src-{}", uuid::Uuid::new_v4()));
    let tree = src.join("Project ünï");
    std::fs::create_dir_all(tree.join("docs/empty dir")).unwrap();
    let big: Vec<u8> = (0..1_300_000u32).map(|i| (i % 253) as u8).collect();
    std::fs::write(tree.join("docs/big.bin"), &big).unwrap();
    std::fs::write(tree.join("readme.txt"), b"hello").unwrap();
    std::fs::write(tree.join("empty.txt"), b"").unwrap();
    let single = src.join("note.md");
    std::fs::write(&single, b"# note").unwrap();

    let t = h.client.transfers.clone();
    let c = ClipboardContent::Files(vec![tree.clone(), single.clone()]);
    tokio::task::spawn_blocking(move || t.share_local(c))
        .await
        .unwrap();
    wait_until("files on the host clipboard", T, || {
        matches!(
            h.host_fake.rich.lock().as_ref(),
            Some(ClipboardContent::Files(_))
        )
    })
    .await
    .unwrap();
    let Some(ClipboardContent::Files(paths)) = h.host_fake.rich.lock().clone() else {
        unreachable!()
    };
    assert_eq!(paths.len(), 2);
    let inbox = h.host.transfers.inbox().to_path_buf();
    assert!(paths.iter().all(|p| p.starts_with(&inbox)), "{paths:?}");
    let got = paths.iter().find(|p| p.ends_with("Project ünï")).unwrap();
    assert_eq!(
        std::fs::read(got.join("docs").join("big.bin")).unwrap(),
        big
    );
    assert_eq!(std::fs::read(got.join("readme.txt")).unwrap(), b"hello");
    assert_eq!(std::fs::read(got.join("empty.txt")).unwrap(), b"");
    assert!(got.join("docs").join("empty dir").is_dir());
    let note = paths.iter().find(|p| p.ends_with("note.md")).unwrap();
    assert_eq!(std::fs::read(note).unwrap(), b"# note");
    let _ = std::fs::remove_dir_all(src);
}

/// A receiver with a smaller limit refuses the offer: nothing is written or put on its
/// clipboard, and the sender stops.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oversized_transfer_is_refused_by_the_receiver() {
    use flowkvm_input_windows::ClipboardContent;
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_links(&h).await;
    h.client.cfg.write().clipboard.max_transfer_mb = 1;
    let png: Vec<u8> = vec![7; 3 << 20];
    let t = h.host.transfers.clone();
    tokio::task::spawn_blocking(move || t.share_local(ClipboardContent::Image { png, text: None }))
        .await
        .unwrap();
    wait_until("sender stopped", T, || {
        h.host.transfers.views().first().is_some_and(|v| {
            matches!(
                v.state,
                crate::transfer::TransferState::Cancelled | crate::transfer::TransferState::Failed
            )
        })
    })
    .await
    .unwrap();
    assert!(h.client_fake.rich.lock().is_none());
}

/// Files copied on one PC are only announced; nothing is sent until they are pasted on the
/// other, and then each file streams on request, byte for byte. A newer copy makes the old
/// one unavailable.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn files_are_fetched_only_when_pasted() {
    use flowkvm_input_windows::ClipboardContent;
    use std::io::Read;
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_links(&h).await;
    h.host_fake
        .virtual_ok
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let src = std::env::temp_dir().join(format!("flowkvm-lazy-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(src.join("folder/sub")).unwrap();
    let big: Vec<u8> = (0..2_500_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(src.join("folder/sub/big.bin"), &big).unwrap();
    std::fs::write(src.join("folder/a.txt"), b"alpha").unwrap();

    let t = h.client.transfers.clone();
    let c = ClipboardContent::Files(vec![src.join("folder")]);
    tokio::task::spawn_blocking(move || t.share_local(c))
        .await
        .unwrap();
    wait_until("files offered on the host clipboard", T, || {
        h.host_fake.virtual_files.lock().is_some()
    })
    .await
    .unwrap();
    // Nothing moved yet: no transfer shown on either side, no file list written.
    assert!(
        h.client.transfers.views().is_empty(),
        "no data sent on copy"
    );
    assert!(h.host_fake.rich.lock().is_none());

    let (entries, source) = h.host_fake.virtual_files.lock().clone().unwrap();
    let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    assert!(paths.contains(&"folder") && paths.contains(&"folder/sub/big.bin"));
    // "Paste": read every file through its stream, like Explorer does.
    let got = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for (i, e) in entries.iter().enumerate().filter(|(_, e)| !e.dir) {
            let mut r = source.open(i);
            let mut data = Vec::new();
            r.read_to_end(&mut data).unwrap();
            out.push((e.path.clone(), data));
        }
        out
    })
    .await
    .unwrap();
    let file = |p: &str| got.iter().find(|(n, _)| n == p).unwrap().1.clone();
    assert_eq!(file("folder/sub/big.bin"), big);
    assert_eq!(file("folder/a.txt"), b"alpha");
    wait_until("both sides show the paste done", T, || {
        let done = |v: Vec<crate::transfer::TransferView>| {
            v.first()
                .is_some_and(|v| v.state == crate::transfer::TransferState::Done)
        };
        done(h.client.transfers.views()) && done(h.host.transfers.views())
    })
    .await
    .unwrap();

    // Copy something else: the earlier files can no longer be fetched.
    let (old_entries, old_source) = h.host_fake.virtual_files.lock().clone().unwrap();
    std::fs::write(src.join("other.txt"), b"new").unwrap();
    let t = h.client.transfers.clone();
    let c = ClipboardContent::Files(vec![src.join("other.txt")]);
    tokio::task::spawn_blocking(move || t.share_local(c))
        .await
        .unwrap();
    wait_until("new copy offered", T, || {
        h.host_fake
            .virtual_files
            .lock()
            .as_ref()
            .is_some_and(|(e, _)| e.len() == 1)
    })
    .await
    .unwrap();
    let idx = old_entries.iter().position(|e| !e.dir).unwrap();
    let res = tokio::task::spawn_blocking(move || {
        let mut d = Vec::new();
        old_source.open(idx).read_to_end(&mut d)
    })
    .await
    .unwrap();
    assert!(res.is_err(), "superseded files must not be served");
    let _ = std::fs::remove_dir_all(src);
}

/// Each PC tells the other its battery and Wi-Fi signal; formatted text survives the trip.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn device_status_and_rich_text_reach_the_other_pc() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    *h.client.hub.local_device.write() = flowkvm_protocol::DeviceStatus {
        battery: Some(42),
        charging: true,
        wifi: Some(70),
        macs: vec![[1, 2, 3, 4, 5, 6]],
        idle_s: Some(3),
    };
    h.client.send_control(Control::DeviceStatus(
        h.client.hub.local_device.read().clone(),
    ));
    wait_until("host sees the laptop's battery", T, || {
        h.host
            .hub
            .sessions
            .read()
            .first()
            .and_then(|s| s.device.lock().clone())
            .is_some_and(|d| d.battery == Some(42) && d.wifi == Some(70))
    })
    .await
    .unwrap();
    let id = flowkvm_security::hex(&h.client_store.machine_id);
    assert!(h.host.wake.can_wake(&id), "the laptop can be woken later");

    crate::host::on_local_clipboard(&h.host, "Bold".into(), Some("<b>Bold</b>".into()));
    wait_until("formatted text on the laptop", T, || {
        h.client.platform.clipboard_read(1000).as_deref() == Some("Bold")
    })
    .await
    .unwrap();
}

/// "Send to PC": files land in the receiver's chosen folder (renamed when the name is taken)
/// and its clipboard stays as it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sent_files_land_in_the_chosen_folder() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_links(&h).await;
    let base = std::env::temp_dir().join(format!("flowkvm-send-{}", uuid::Uuid::new_v4()));
    let dest = base.join("Inbox");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("report.txt"), b"old").unwrap();
    h.host.cfg.write().clipboard.save_to = dest.display().to_string();
    let src = base.join("report.txt");
    std::fs::write(&src, b"new report").unwrap();

    let t = h.client.transfers.clone();
    let n = tokio::task::spawn_blocking(move || t.send_files(vec![src], None))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(n, 1);
    let got = dest.join("report (2).txt");
    wait_until("file saved in the chosen folder", T, || got.is_file())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&got).unwrap(), b"new report");
    assert_eq!(std::fs::read(dest.join("report.txt")).unwrap(), b"old");
    assert!(h.host_fake.rich.lock().is_none(), "clipboard untouched");
    let _ = std::fs::remove_dir_all(base);
}

/// Two-way control: the host tells the client where its screens are, and the client starts
/// capturing its own keyboard and mouse for the host.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_way_arrangement_starts_capture_on_the_client() {
    let h = Harness::start(HarnessOptions {
        two_way: true,
        ..Default::default()
    })
    .await
    .unwrap();
    wait_until("client captures for the host", T, || {
        h.client.capture.lock().is_some()
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_two_way_capture_unless_turned_on() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(h.client.capture.lock().is_none());
}

/// Files sent on purpose go through whole, even past the receiver's clipboard size limit
/// (that limit is for what is copied).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn big_sent_file_arrives_past_the_clipboard_limit() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_links(&h).await;
    let base = std::env::temp_dir().join(format!("flowkvm-big-{}", uuid::Uuid::new_v4()));
    let dest = base.join("Inbox");
    std::fs::create_dir_all(&dest).unwrap();
    h.host.cfg.write().clipboard.save_to = dest.display().to_string();
    h.host.cfg.write().clipboard.max_transfer_mb = 1;
    h.client.cfg.write().clipboard.max_transfer_mb = 1;
    let src = base.join("big.bin");
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&src).unwrap();
        let block: Vec<u8> = (0..(1 << 20) as u32).map(|i| (i % 251) as u8).collect();
        for _ in 0..24 {
            f.write_all(&block).unwrap();
        }
    }
    let t = h.client.transfers.clone();
    tokio::task::spawn_blocking(move || t.send_files(vec![src], None))
        .await
        .unwrap()
        .unwrap();
    let got = dest.join("big.bin");
    wait_until("big file saved", Duration::from_secs(120), || {
        got.metadata().map(|m| m.len() == 24 << 20).unwrap_or(false)
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "views: {:?} / {:?}",
            h.client.transfers.views(),
            h.host.transfers.views()
        )
    });
    let _ = std::fs::remove_dir_all(base);
}

/// Options that work across PCs reach the controlled PC (which follows them), and a keep-awake
/// request lights the other PC's screen.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shared_settings_and_keep_awake_reach_the_other_pc() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    let mut events = h.client.hub.events.subscribe();
    wait_until("peer info exchanged", T, || {
        h.host
            .hub
            .sessions
            .read()
            .first()
            .is_some_and(|s| s.peer_can(flowkvm_protocol::caps::SETTINGS_SYNC))
    })
    .await
    .unwrap();
    h.host
        .broadcast(Control::Setting("lock_together".into(), true));
    let got = tokio::time::timeout(T, async {
        loop {
            // (The host also sends all its shared options when a PC connects.)
            if let Ok(crate::status::EngineEvent::PeerSetting { name, on, .. }) =
                events.recv().await
            {
                if name == "lock_together" && on {
                    return (name, on);
                }
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(got, ("lock_together".to_string(), true));

    h.host.broadcast(Control::KeepAwake);
    wait_until("the laptop was asked to stay awake", T, || {
        h.client.hub.woken_by_peer.lock().is_some()
    })
    .await
    .unwrap();
}

/// Two-way control end to end: the controlled PC's own keyboard and mouse, captured there,
/// are played on the PC that shares.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_way_keys_and_clicks_from_the_client_play_on_the_host() {
    use flowkvm_protocol::keys::hid;
    let h = Harness::start(HarnessOptions {
        two_way: true,
        ..Default::default()
    })
    .await
    .unwrap();
    wait_until("client captures for the host", T, || {
        h.client_fake.hooked.lock().is_some()
    })
    .await
    .unwrap();
    {
        let mut g = h.client_fake.hooked.lock();
        let r = g.as_mut().unwrap();
        r.handle(crate::router::RouterCommand::JumpTo(1));
        assert_eq!(r.owner(), 1, "the client's pointer is on the host");
        r.on_key(hid::letter(b'A').unwrap(), false);
        r.on_key(hid::letter(b'A').unwrap(), true);
        r.on_mouse(RawMouse::Button {
            button: MouseButton::Left,
            down: true,
            x: 0,
            y: 0,
        });
        r.on_mouse(RawMouse::Button {
            button: MouseButton::Left,
            down: false,
            x: 0,
            y: 0,
        });
    }
    let typed = |up: bool| {
        h.host_fake.injected.lock().iter().any(|e| {
            matches!(e, InputEvent::Key(k) if k.code == hid::letter(b'A').unwrap() && k.up == up)
        })
    };
    wait_until("the key typed on the host", T, || {
        typed(false) && typed(true)
    })
    .await
    .unwrap_or_else(|_| panic!("host injected: {:?}", h.host_fake.injected.lock()));
    wait_until("the click on the host", T, || {
        h.host_fake
            .injected
            .lock()
            .iter()
            .any(|e| matches!(e, InputEvent::Button(b) if b.button == MouseButton::Left))
    })
    .await
    .unwrap();
}

/// While someone is using another PC, files go at a gentle pace; and either side can cancel
/// a transfer in progress, which stops it on both.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transfers_are_paced_while_input_flows_and_can_be_cancelled() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_links(&h).await;
    let base = std::env::temp_dir().join(format!("flowkvm-cancel-{}", uuid::Uuid::new_v4()));
    let dest = base.join("Inbox");
    std::fs::create_dir_all(&dest).unwrap();
    h.host.cfg.write().clipboard.save_to = dest.display().to_string();
    let src = base.join("big.bin");
    std::fs::write(&src, vec![7u8; 24 << 20]).unwrap();
    // Someone is using the PCs: 24 MB takes about two seconds instead of a blink.
    h.client
        .transfers
        .input_busy
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let t = h.client.transfers.clone();
    tokio::task::spawn_blocking(move || t.send_files(vec![src], None))
        .await
        .unwrap()
        .unwrap();
    let key = || {
        h.host
            .transfers
            .views()
            .iter()
            .find(|v| v.key.starts_with("in-") && v.done > 0)
            .map(|v| v.key.clone())
    };
    wait_until("receiving started", T, || key().is_some())
        .await
        .unwrap();
    h.host.transfers.cancel(&key().unwrap());
    wait_until("the sender stopped too", T, || {
        h.client.transfers.views().iter().any(|v| {
            v.state == crate::transfer::TransferState::Cancelled
                || v.state == crate::transfer::TransferState::Failed
        })
    })
    .await
    .unwrap_or_else(|_| panic!("sender: {:?}", h.client.transfers.views()));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!dest.join("big.bin").exists(), "nothing was saved");
    let _ = std::fs::remove_dir_all(base);
}

/// The PC that shares tells a controlled PC whether the pointer is on it (to dim the screens
/// without the pointer).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn controlled_pc_learns_whether_it_has_the_pointer() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_until("told the pointer isn't there", T, || {
        !h.client.hub.pointer_here.load(Relaxed)
    })
    .await
    .unwrap();
    let id = h.client_store.machine_id;
    h.host.tell_pointer(Some(id));
    wait_until("told the pointer arrived", T, || {
        h.client.hub.pointer_here.load(Relaxed)
    })
    .await
    .unwrap();
    h.host.tell_pointer(None);
    wait_until("told the pointer left", T, || {
        !h.client.hub.pointer_here.load(Relaxed)
    })
    .await
    .unwrap();
}

/// "Power actions for all PCs" reach the other PC, which follows unless it turned that off.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn power_actions_reach_the_other_pc_unless_refused() {
    use flowkvm_protocol::PowerAction;
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    let mut events = h.client.hub.events.subscribe();
    wait_until("peer info exchanged", T, || {
        h.host
            .hub
            .sessions
            .read()
            .first()
            .is_some_and(|s| s.peer_can(flowkvm_protocol::caps::POWER))
    })
    .await
    .unwrap();
    let asked = |events: &mut tokio::sync::broadcast::Receiver<crate::status::EngineEvent>| {
        let mut got = None;
        while let Ok(e) = events.try_recv() {
            if let crate::status::EngineEvent::Notice { message } = e {
                if message.contains("asked this PC to") {
                    got = Some(message);
                }
            }
        }
        got
    };
    h.host.broadcast(Control::Power(PowerAction::Sleep));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let m = asked(&mut events).expect("the laptop was asked");
    assert!(m.ends_with("to sleep"), "{m}");

    h.client.cfg.write().input.accept_power_actions = false;
    h.host.broadcast(Control::Power(PowerAction::ShutDown));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(asked(&mut events).is_none(), "refused when turned off");
}

/// Copied text joins the clipboard history on both PCs, with the PC it was copied on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipboard_history_remembers_where_text_was_copied() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    crate::host::on_local_clipboard(&h.host, "copied on the desk".into(), None);
    wait_until("the laptop remembers it", T, || {
        h.client
            .hub
            .clip_history
            .lock()
            .front()
            .is_some_and(|e| e.text == "copied on the desk" && e.from == h.host.name)
    })
    .await
    .unwrap();
    // Landing on the laptop's clipboard doesn't relabel it as copied there.
    h.client.hub.remember_clip("copied on the desk", "LAPTOP");
    assert_eq!(h.client.hub.clip_history.lock()[0].from, h.host.name);
    h.client.hub.remember_clip("second", "LAPTOP");
    assert_eq!(h.client.hub.clip_history.lock().len(), 2);
    assert_eq!(h.client.hub.clip_history.lock()[0].text, "second");
}

/// Microphone sharing: the PC that wants it asks, the other records and streams it, and it is
/// played into the first PC's virtual cable; asking to stop stops it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pcs_microphone_plays_on_the_pc_that_asked() {
    use std::sync::atomic::Ordering::Relaxed;
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_links(&h).await;
    let laptop = h.client_store.machine_id;
    h.host.transfers.use_mic_from(Some(laptop));
    wait_until("the laptop's microphone plays here", T, || {
        h.host_fake.mic_played.load(Relaxed) > 4800
    })
    .await
    .unwrap();
    // Not asked: nothing goes the other way.
    assert_eq!(h.client_fake.mic_played.load(Relaxed), 0);
    h.host.transfers.use_mic_from(None);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let after = h.host_fake.mic_played.load(Relaxed);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        h.host_fake.mic_played.load(Relaxed) - after < 1000,
        "stopped"
    );
}

/// Camera sharing: frames of the PC that was asked show on the PC that asked, until it stops.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pcs_camera_shows_on_the_pc_that_asked() {
    use std::sync::atomic::Ordering::Relaxed;
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_links(&h).await;
    h.host
        .transfers
        .use_cam_from(Some(h.client_store.machine_id));
    wait_until("the laptop's camera shows here", T, || {
        h.host_fake.cam_shown.load(Relaxed) > 5
    })
    .await
    .unwrap();
    assert_eq!(h.client_fake.cam_shown.load(Relaxed), 0);
    h.host.transfers.use_cam_from(None);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let after = h.host_fake.cam_shown.load(Relaxed);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(h.host_fake.cam_shown.load(Relaxed) - after < 3, "stopped");
}

/// When a PC connects, the sharing PC sends it the options kept the same on every PC (it starts
/// from the sharing PC's values), not only the shared ones.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_connecting_pc_gets_the_sharing_pcs_settings() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    let mut events = h.client.hub.events.subscribe();
    // Connected already: drop the link so the reconnect is watched from the start.
    h.kill_connections();
    let mut seen = std::collections::HashSet::new();
    let _ = tokio::time::timeout(T * 2, async {
        while let Ok(e) = events.recv().await {
            if let crate::status::EngineEvent::PeerSetting { name, .. } = e {
                seen.insert(name);
                // The shared ones can come after the synced ones: wait for both.
                if seen.contains("two_way")
                    && crate::config::SYNCED_SETTINGS
                        .iter()
                        .all(|n| seen.contains(*n))
                {
                    break;
                }
            }
        }
    })
    .await;
    for name in crate::config::SYNCED_SETTINGS {
        assert!(seen.contains(name), "{name} wasn't sent");
    }
    assert!(seen.contains("two_way"), "shared ones still are");
    // Every synced name maps to a real option both ways.
    let mut c = crate::config::Config::default();
    for name in crate::config::SYNCED_SETTINGS {
        let v = c.shared_setting(name).unwrap();
        assert!(c.set_shared_setting(name, !v));
        assert_eq!(c.shared_setting(name), Some(!v));
    }
}

/// An option kept the same on every PC, changed on the controlled PC, reaches the sharing PC.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_synced_setting_changed_on_the_controlled_pc_reaches_the_sharing_pc() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    let mut events = h.host.hub.events.subscribe();
    wait_until("peer info exchanged", T, || {
        h.client
            .hub
            .sessions
            .read()
            .first()
            .is_some_and(|s| s.peer_can(flowkvm_protocol::caps::SETTINGS_SYNC))
    })
    .await
    .unwrap();
    h.client
        .send_control(Control::Setting("dim_other_screens".into(), false));
    let got = tokio::time::timeout(T, async {
        loop {
            if let Ok(crate::status::EngineEvent::PeerSetting { name, on, .. }) =
                events.recv().await
            {
                if name == "dim_other_screens" {
                    return on;
                }
            }
        }
    })
    .await
    .expect("the sharing PC heard about it");
    assert!(!got);
}

/// "Screens off together": the PC in use turned its screen off; the other one follows when the
/// option is on, and not when it is off.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn screens_turn_off_together() {
    use flowkvm_protocol::PowerAction;
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    wait_until("peer info exchanged", T, || {
        h.host
            .hub
            .sessions
            .read()
            .first()
            .is_some_and(|s| s.peer_can(flowkvm_protocol::caps::SCREEN_OFF))
    })
    .await
    .unwrap();
    h.host.broadcast(Control::Power(PowerAction::ScreenOff));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        h.client.hub.screen_off_by_peer.lock().is_none(),
        "off by default"
    );

    h.client.cfg.write().input.screens_off_together = true;
    h.host.broadcast(Control::Power(PowerAction::ScreenOff));
    wait_until("the laptop's screen went off", T, || {
        h.client.hub.screen_off_by_peer.lock().is_some()
    })
    .await
    .unwrap();
}

/// A notification from the controlled PC reaches the PC that shares (which shows it when the
/// pointer is there), with the PC it came from.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn notifications_reach_the_other_pc() {
    let h = Harness::start(HarnessOptions::default()).await.unwrap();
    let mut events = h.host.hub.events.subscribe();
    wait_until("peer info exchanged", T, || {
        h.client
            .hub
            .sessions
            .read()
            .first()
            .is_some_and(|s| s.peer_can(flowkvm_protocol::caps::NOTIFY))
    })
    .await
    .unwrap();
    h.client.send_control(Control::Notify {
        from: "Laptop".into(),
        app: "Mail".into(),
        title: "New message".into(),
        body: "Lunch at 1?".into(),
    });
    let got = tokio::time::timeout(T, async {
        loop {
            if let Ok(crate::status::EngineEvent::PeerNotification {
                from,
                app,
                title,
                body,
            }) = events.recv().await
            {
                return (from, app, title, body);
            }
        }
    })
    .await
    .expect("the desk PC got it");
    assert_eq!(
        got,
        (
            "Laptop".to_string(),
            "Mail".to_string(),
            "New message".to_string(),
            "Lunch at 1?".to_string()
        )
    );
}
