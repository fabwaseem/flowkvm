//! Controlling other PCs from a Wayland session, through the InputCapture portal (GNOME 46+,
//! KDE Plasma 6.1+) and libei.
//!
//! The compositor owns the pointer under Wayland, so FlowKVM can't watch it or warp it. Instead
//! it puts "pointer barriers" on the outer edges of the screens. When the pointer pushes into
//! one, the compositor *activates* the capture: from then on every keyboard and mouse event
//! goes only to FlowKVM (over libei) until FlowKVM *releases* it, with the position the
//! pointer should reappear at. The router decides as usual: an edge without a PC behind it is
//! released straight away.
//!
//! The first time, the desktop asks the user to allow input capture.

use super::capture::WakePipe;
use super::display::{set_pending_release, take_pending_release};
use crate::{HookHandler, RawMouse};
use ashpd::desktop::input_capture::{
    ActivatedBarrier, Barrier, Capabilities, ConnectToEISOptions, CreateSessionOptions,
    EnableOptions, GetZonesOptions, InputCapture, ReleaseOptions, SetPointerBarriersOptions,
};
use flowkvm_protocol::keys::evdev;
use flowkvm_protocol::{MouseButton, WheelAxis};
use futures_util::StreamExt;
use reis::ei;
use reis::event::{DeviceCapability, EiEvent};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use super::capture::SharedHookStats;

/// Which edge of a screen a barrier is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Run capture through the portal until asked to stop. Gives the handler back when the portal
/// isn't available (the caller then only runs housekeeping).
pub(crate) fn run(
    handler: Box<dyn HookHandler>,
    pipe: &WakePipe,
    stats: &SharedHookStats,
) -> Option<Box<dyn HookHandler>> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    let mut handler = handler;
    let ok = rt.block_on(capture(&mut handler, pipe, stats));
    match ok {
        Ok(()) => None,
        Err(e) => {
            eprintln!("FlowKVM: Wayland input capture unavailable: {e}");
            Some(handler)
        }
    }
}

fn barriers(zones: &ashpd::desktop::input_capture::Zones) -> (Vec<Barrier>, HashMap<u32, Edge>) {
    let mut out = Vec::new();
    let mut edges = HashMap::new();
    let mut id = 1u32;
    for r in zones.regions() {
        let (x, y, w, h) = (
            r.x_offset(),
            r.y_offset(),
            r.width() as i32,
            r.height() as i32,
        );
        for (edge, pos) in [
            (Edge::Top, (x, y, x + w - 1, y)),
            (Edge::Bottom, (x, y + h, x + w - 1, y + h)),
            (Edge::Left, (x, y, x, y + h - 1)),
            (Edge::Right, (x + w, y, x + w, y + h - 1)),
        ] {
            if let Some(nz) = NonZeroU32::new(id) {
                out.push(Barrier::new(nz, pos));
                edges.insert(id, edge);
            }
            id += 1;
        }
    }
    (out, edges)
}

fn button_of(code: u32) -> Option<MouseButton> {
    Some(match code {
        0x110 => MouseButton::Left,
        0x111 => MouseButton::Right,
        0x112 => MouseButton::Middle,
        0x113 => MouseButton::X1,
        0x114 => MouseButton::X2,
        _ => return None,
    })
}

async fn capture(
    handler: &mut Box<dyn HookHandler>,
    pipe: &WakePipe,
    stats: &SharedHookStats,
) -> Result<(), String> {
    let e = |x: ashpd::Error| x.to_string();
    let portal = InputCapture::new().await.map_err(e)?;
    let caps = Capabilities::KEYBOARD | Capabilities::POINTER;
    let (session, _) = portal
        .create_session(None, CreateSessionOptions::default().set_capabilities(caps))
        .await
        .map_err(e)?;
    let fd = portal
        .connect_to_eis(&session, ConnectToEISOptions::default())
        .await
        .map_err(e)?;
    let context = ei::Context::new(UnixStream::from(fd)).map_err(|x| x.to_string())?;
    let (_conn, mut events) = context
        .handshake_tokio("FlowKVM", ei::handshake::ContextType::Receiver)
        .await
        .map_err(|x| x.to_string())?;

    let zones = portal
        .zones(&session, GetZonesOptions::default())
        .await
        .map_err(e)?
        .response()
        .map_err(e)?;
    let (list, edges) = barriers(&zones);
    let _ = portal
        .set_pointer_barriers(
            &session,
            &list,
            zones.zone_set(),
            SetPointerBarriersOptions::default(),
        )
        .await
        .map_err(e)?
        .response();
    portal
        .enable(&session, EnableOptions::default())
        .await
        .map_err(e)?;
    stats.capturing.store(true, Relaxed);

    let mut activated = portal.receive_activated().await.map_err(e)?;
    let mut deactivated = portal.receive_deactivated().await.map_err(e)?;
    let mut tick = tokio::time::interval(Duration::from_millis(10));
    let mut ticks = 0u32;
    // Capture in progress: (activation id, where the pointer was).
    let mut active: Option<(Option<u32>, (f64, f64))> = None;
    // Sub-pixel motion carried over.
    let mut frac = (0.0f32, 0.0f32);

    let release = |active: &mut Option<(Option<u32>, (f64, f64))>| {
        let a = active.take();
        let pos = take_pending_release()
            .map(|(x, y)| (x as f64, y as f64))
            .or(a.map(|a| a.1));
        let mut o = ReleaseOptions::default();
        if let Some((id, _)) = a {
            o = o.set_activation_id(id);
        }
        if let Some(p) = pos {
            o = o.set_cursor_position(p);
        }
        o
    };

    while !pipe.stop.load(Relaxed) {
        tokio::select! {
            Some(a) = activated.next() => {
                let Some((cx, cy)) = a.cursor_position() else { continue };
                let (cx, cy) = (cx as i32, cy as i32);
                let edge = match a.barrier_id() {
                    Some(ActivatedBarrier::Barrier(id)) => edges.get(&id.get()).copied(),
                    _ => None,
                };
                // Tell the router the pointer is pushing past this edge.
                let past = match edge {
                    Some(Edge::Left) => (cx - 2, cy),
                    Some(Edge::Right) => (cx + 2, cy),
                    Some(Edge::Top) => (cx, cy - 2),
                    Some(Edge::Bottom) => (cx, cy + 2),
                    None => (cx, cy),
                };
                stats.mouse_events.fetch_add(1, Relaxed);
                handler.on_mouse(RawMouse::Move { x: cx, y: cy });
                handler.on_mouse(RawMouse::Move { x: past.0, y: past.1 });
                active = Some((a.activation_id(), (cx as f64, cy as f64)));
                frac = (0.0, 0.0);
                if !handler.is_remote() {
                    // No PC behind this edge (or switching is off): give the pointer back.
                    let o = release(&mut active);
                    let _ = portal.release(&session, o).await;
                }
            }
            Some(_) = deactivated.next() => {
                // The desktop ended the capture by itself.
                active = None;
                if handler.is_remote() {
                    handler.on_capture_lost();
                }
            }
            ev = events.next() => {
                let Some(Ok(ev)) = ev else { break };
                if let EiEvent::SeatAdded(s) = &ev {
                    s.seat.bind_capabilities(
                        DeviceCapability::Pointer
                            | DeviceCapability::Keyboard
                            | DeviceCapability::Scroll
                            | DeviceCapability::Button,
                    );
                    let _ = context.flush();
                    continue;
                }
                if active.is_none() {
                    continue;
                }
                match ev {
                    EiEvent::PointerMotion(m) => {
                        stats.mouse_events.fetch_add(1, Relaxed);
                        let (fx, fy) = (m.dx + frac.0, m.dy + frac.1);
                        let (dx, dy) = (fx.trunc(), fy.trunc());
                        frac = (fx - dx, fy - dy);
                        if dx != 0.0 || dy != 0.0 {
                            handler.on_mouse_delta(dx as i32, dy as i32);
                        }
                    }
                    EiEvent::Button(b) => {
                        stats.mouse_events.fetch_add(1, Relaxed);
                        if let Some(button) = button_of(b.button) {
                            let down = matches!(b.state, ei::button::ButtonState::Press);
                            handler.on_mouse(RawMouse::Button { button, down, x: 0, y: 0 });
                        }
                    }
                    EiEvent::ScrollDiscrete(s) => {
                        stats.mouse_events.fetch_add(1, Relaxed);
                        // libei counts 120 per wheel notch, down positive.
                        if s.discrete_dy != 0 {
                            handler.on_mouse(RawMouse::Wheel { axis: WheelAxis::Vertical, delta: -s.discrete_dy, x: 0, y: 0 });
                        }
                        if s.discrete_dx != 0 {
                            handler.on_mouse(RawMouse::Wheel { axis: WheelAxis::Horizontal, delta: s.discrete_dx, x: 0, y: 0 });
                        }
                    }
                    EiEvent::ScrollDelta(s) => {
                        stats.mouse_events.fetch_add(1, Relaxed);
                        let (dx, dy) = ((s.dx * 4.0) as i32, (s.dy * 4.0) as i32);
                        if dy != 0 {
                            handler.on_mouse(RawMouse::Wheel { axis: WheelAxis::Vertical, delta: -dy, x: 0, y: 0 });
                        }
                        if dx != 0 {
                            handler.on_mouse(RawMouse::Wheel { axis: WheelAxis::Horizontal, delta: dx, x: 0, y: 0 });
                        }
                    }
                    EiEvent::KeyboardKey(k) => {
                        stats.key_events.fetch_add(1, Relaxed);
                        let up = matches!(k.state, ei::keyboard::KeyState::Released);
                        handler.on_hid_key(evdev::to_hid(k.key as u16), up);
                    }
                    _ => {}
                }
                if active.is_some() && !handler.is_remote() {
                    // Control came back to this PC: release where the router put the pointer.
                    let o = release(&mut active);
                    let _ = portal.release(&session, o).await;
                }
            }
            _ = tick.tick() => {
                handler.on_wake();
                ticks += 1;
                if ticks.is_multiple_of(10) {
                    handler.on_tick();
                }
                if active.is_some() && !handler.is_remote() {
                    let o = release(&mut active);
                    let _ = portal.release(&session, o).await;
                }
            }
        }
    }
    if active.is_some() {
        let o = release(&mut active);
        let _ = portal.release(&session, o).await;
    }
    let _ = session.close().await;
    stats.capturing.store(false, Relaxed);
    set_pending_release(None);
    Ok(())
}
