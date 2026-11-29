//! Screen topology and virtual layout engine.
//!
//! Every machine keeps its monitors in its own virtual-desktop coordinates (physical pixels,
//! possibly negative). The layout places each machine into a shared *world* space with an
//! offset (the host is at (0,0)). Transitions happen where a monitor edge of one machine
//! touches (within `adjacency_tolerance`) a monitor of another machine in world space.
//!
//! Nothing here allocates on the per-event path (`move_remote`, `local_edge_transition`).

use flowkvm_protocol::MonitorInfo;
use serde::{Deserialize, Serialize};

/// Index of a machine inside a [`Layout`]. 0 is always the host.
pub type MachineIdx = u8;
pub const HOST: MachineIdx = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    /// Exclusive right edge.
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    /// Exclusive bottom edge.
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn clamp(&self, x: i32, y: i32) -> (i32, i32) {
        (
            x.clamp(self.x, self.right() - 1),
            y.clamp(self.y, self.bottom() - 1),
        )
    }
    fn distance_sq(&self, x: i32, y: i32) -> i64 {
        let (cx, cy) = self.clamp(x, y);
        let dx = (x - cx) as i64;
        let dy = (y - cy) as i64;
        dx * dx + dy * dy
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(
            x,
            y,
            self.right().max(o.right()) - x,
            self.bottom().max(o.bottom()) - y,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];
    pub fn opposite(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
        }
    }
}

/// One monitor in machine-local virtual-desktop coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Monitor {
    pub id: String,
    pub rect: Rect,
    pub dpi: u16,
    pub primary: bool,
}

impl From<&MonitorInfo> for Monitor {
    fn from(m: &MonitorInfo) -> Self {
        Monitor {
            id: m.id.clone(),
            rect: Rect::new(m.x, m.y, m.width as i32, m.height as i32),
            dpi: m.dpi,
            primary: m.primary,
        }
    }
}

/// A machine's monitors and its placement in world space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineScreens {
    pub monitors: Vec<Monitor>,
    /// World offset added to local coordinates.
    pub offset: (i32, i32),
}

impl MachineScreens {
    pub fn bounds(&self) -> Option<Rect> {
        self.monitors
            .iter()
            .map(|m| m.rect)
            .reduce(|a, b| a.union(&b))
    }
    pub fn primary(&self) -> Option<&Monitor> {
        self.monitors
            .iter()
            .find(|m| m.primary)
            .or(self.monitors.first())
    }
}

/// Tuning for transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutOptions {
    /// Pixels near each corner of a monitor edge where no transition fires.
    pub corner_dead_zone: i32,
    /// Max world-space gap/overlap between two edges still considered touching.
    pub adjacency_tolerance: i32,
    /// How far inside the entry edge the cursor is placed after a transition.
    pub entry_inset: i32,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            corner_dead_zone: 0,
            adjacency_tolerance: 8,
            entry_inset: 1,
        }
    }
}

/// An edge that was disabled by the user.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EdgeRef {
    pub machine: MachineIdx,
    pub monitor_id: String,
    pub side: Side,
}

/// Result of crossing a linked edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition {
    pub to_machine: MachineIdx,
    pub to_monitor: usize,
    /// Entry point in the target machine's local coordinates.
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveOutcome {
    Moved { x: i32, y: i32 },
    Transition(Transition),
}

/// The complete arrangement used by the router.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    machines: Vec<MachineScreens>,
    disabled: Vec<(MachineIdx, usize, Side)>,
    pub options: LayoutOptions,
}

impl Layout {
    pub fn new(machines: Vec<MachineScreens>, options: LayoutOptions) -> Self {
        Self {
            machines,
            disabled: Vec::new(),
            options,
        }
    }

    pub fn with_disabled_edges(mut self, edges: &[EdgeRef]) -> Self {
        self.disabled.clear();
        for e in edges {
            if let Some(m) = self.machines.get(e.machine as usize) {
                if let Some(i) = m.monitors.iter().position(|mon| mon.id == e.monitor_id) {
                    self.disabled.push((e.machine, i, e.side));
                }
            }
        }
        self
    }

    pub fn machines(&self) -> &[MachineScreens] {
        &self.machines
    }

    pub fn machine(&self, m: MachineIdx) -> Option<&MachineScreens> {
        self.machines.get(m as usize)
    }

    pub fn world_rect(&self, m: MachineIdx, mon: usize) -> Rect {
        let ms = &self.machines[m as usize];
        ms.monitors[mon].rect.offset(ms.offset.0, ms.offset.1)
    }

    /// Monitor of machine `m` containing local point (x, y).
    pub fn monitor_at(&self, m: MachineIdx, x: i32, y: i32) -> Option<usize> {
        self.machines
            .get(m as usize)?
            .monitors
            .iter()
            .position(|mon| mon.rect.contains(x, y))
    }

    /// Monitor of machine `m` nearest to local point (x, y).
    pub fn nearest_monitor(&self, m: MachineIdx, x: i32, y: i32) -> Option<usize> {
        let ms = self.machines.get(m as usize)?;
        (0..ms.monitors.len()).min_by_key(|&i| ms.monitors[i].rect.distance_sq(x, y))
    }

    /// Clamp a local point to the nearest monitor of `m`.
    pub fn clamp_to_machine(&self, m: MachineIdx, x: i32, y: i32) -> (i32, i32) {
        match self.nearest_monitor(m, x, y) {
            Some(i) => self.machines[m as usize].monitors[i].rect.clamp(x, y),
            None => (x, y),
        }
    }

    /// Center of a machine's primary monitor, local coordinates.
    pub fn primary_center(&self, m: MachineIdx) -> Option<(i32, i32)> {
        let p = self.machines.get(m as usize)?.primary()?;
        Some((p.rect.x + p.rect.w / 2, p.rect.y + p.rect.h / 2))
    }

    fn is_disabled(&self, m: MachineIdx, mon: usize, side: Side) -> bool {
        self.disabled
            .iter()
            .any(|&(dm, di, ds)| dm == m && di == mon && ds == side)
    }

    fn in_dead_zone(&self, r: &Rect, side: Side, along: i32) -> bool {
        let dz = self.options.corner_dead_zone;
        if dz <= 0 {
            return false;
        }
        let (lo, hi) = match side {
            Side::Left | Side::Right => (r.y, r.bottom()),
            Side::Top | Side::Bottom => (r.x, r.right()),
        };
        along < lo + dz || along >= hi - dz
    }

    /// Find what lies across `side` of monitor `mon` of machine `m` at world coordinate `along`
    /// (y for left/right, x for top/bottom). Returns the target in its local coordinates.
    pub fn link_at(&self, m: MachineIdx, mon: usize, side: Side, along: i32) -> Option<Transition> {
        if self.is_disabled(m, mon, side) {
            return None;
        }
        let src = self.world_rect(m, mon);
        if self.in_dead_zone(&src, side, along) {
            return None;
        }
        let tol = self.options.adjacency_tolerance.max(0);
        let inset = self.options.entry_inset.max(0);
        for (ti, tm) in self.machines.iter().enumerate() {
            let ti = ti as MachineIdx;
            if ti == m {
                continue;
            }
            for (tmi, tmon) in tm.monitors.iter().enumerate() {
                if self.is_disabled(ti, tmi, side.opposite()) {
                    continue;
                }
                let t = tmon.rect.offset(tm.offset.0, tm.offset.1);
                let touching = match side {
                    Side::Right => (t.x - src.right()).abs() <= tol,
                    Side::Left => (src.x - t.right()).abs() <= tol,
                    Side::Bottom => (t.y - src.bottom()).abs() <= tol,
                    Side::Top => (src.y - t.bottom()).abs() <= tol,
                };
                if !touching {
                    continue;
                }
                let (wx, wy) = match side {
                    Side::Right => (t.x + inset, along),
                    Side::Left => (t.right() - 1 - inset, along),
                    Side::Bottom => (along, t.y + inset),
                    Side::Top => (along, t.bottom() - 1 - inset),
                };
                let within = match side {
                    Side::Left | Side::Right => along >= t.y && along < t.bottom(),
                    Side::Top | Side::Bottom => along >= t.x && along < t.right(),
                };
                if !within {
                    continue;
                }
                let (cx, cy) = t.clamp(wx, wy);
                return Some(Transition {
                    to_machine: ti,
                    to_monitor: tmi,
                    x: cx - tm.offset.0,
                    y: cy - tm.offset.1,
                });
            }
        }
        None
    }

    /// Host-local edge check. Windows clamps the real cursor, so a transition fires when `pt`
    /// sits on the outermost pixel of a linked side and the motion is not moving away from it.
    pub fn local_edge_transition(
        &self,
        m: MachineIdx,
        prev: (i32, i32),
        pt: (i32, i32),
    ) -> Option<Transition> {
        let mon = self.monitor_at(m, pt.0, pt.1)?;
        let ms = &self.machines[m as usize];
        let r = ms.monitors[mon].rect;
        let (x, y) = pt;
        for side in Side::ALL {
            let (on_edge, toward, beyond) = match side {
                Side::Left => (x == r.x, x <= prev.0, (x - 1, y)),
                Side::Right => (x == r.right() - 1, x >= prev.0, (x + 1, y)),
                Side::Top => (y == r.y, y <= prev.1, (x, y - 1)),
                Side::Bottom => (y == r.bottom() - 1, y >= prev.1, (x, y + 1)),
            };
            if !on_edge || !toward {
                continue;
            }
            // Another local monitor continues past this edge: Windows will move there itself.
            if self.monitor_at(m, beyond.0, beyond.1).is_some() {
                continue;
            }
            let along = match side {
                Side::Left | Side::Right => y + ms.offset.1,
                Side::Top | Side::Bottom => x + ms.offset.0,
            };
            if let Some(t) = self.link_at(m, mon, side, along) {
                return Some(t);
            }
        }
        None
    }

    /// Advance the (unclamped) cursor model of machine `m` by a delta. Motion is applied per
    /// axis (x first) so that diagonal motion along an edge behaves predictably.
    pub fn move_remote(&self, m: MachineIdx, pos: (i32, i32), delta: (i32, i32)) -> MoveOutcome {
        let mut p = self.clamp_to_machine(m, pos.0, pos.1);
        for axis in 0..2 {
            let d = if axis == 0 { delta.0 } else { delta.1 };
            if d == 0 {
                continue;
            }
            match self.step_axis(m, p, d, axis == 0) {
                Ok(np) => p = np,
                Err(t) => return MoveOutcome::Transition(t),
            }
        }
        MoveOutcome::Moved { x: p.0, y: p.1 }
    }

    fn step_axis(
        &self,
        m: MachineIdx,
        p: (i32, i32),
        d: i32,
        horizontal: bool,
    ) -> Result<(i32, i32), Transition> {
        let q = if horizontal {
            (p.0.saturating_add(d), p.1)
        } else {
            (p.0, p.1.saturating_add(d))
        };
        if self.monitor_at(m, q.0, q.1).is_some() {
            return Ok(q);
        }
        let Some(mon) = self.monitor_at(m, p.0, p.1) else {
            return Ok(self.clamp_to_machine(m, q.0, q.1));
        };
        let ms = &self.machines[m as usize];
        let r = ms.monitors[mon].rect;
        let side = match (horizontal, d > 0) {
            (true, true) => Side::Right,
            (true, false) => Side::Left,
            (false, true) => Side::Bottom,
            (false, false) => Side::Top,
        };
        let along = if horizontal {
            p.1 + ms.offset.1
        } else {
            p.0 + ms.offset.0
        };
        // Only a crossing of the monitor's own boundary can transition.
        let crosses = match side {
            Side::Right => q.0 >= r.right(),
            Side::Left => q.0 < r.x,
            Side::Bottom => q.1 >= r.bottom(),
            Side::Top => q.1 < r.y,
        };
        if crosses {
            if let Some(t) = self.link_at(m, mon, side, along) {
                return Err(t);
            }
        }
        Ok(r.clamp(q.0, q.1))
    }

    /// Default world offset for a machine that has no saved placement: to the right of
    /// everything placed so far, top-aligned with the host's primary monitor.
    pub fn default_offset(&self, screens: &MachineScreens) -> (i32, i32) {
        let world_right = self
            .machines
            .iter()
            .filter_map(|m| m.bounds().map(|b| b.offset(m.offset.0, m.offset.1)))
            .map(|b| b.right())
            .max()
            .unwrap_or(0);
        let host_top = self
            .machines
            .first()
            .and_then(|h| h.primary())
            .map(|p| p.rect.y)
            .unwrap_or(0);
        let b = screens.bounds().unwrap_or(Rect::new(0, 0, 0, 0));
        let top = screens.primary().map(|p| p.rect.y).unwrap_or(b.y);
        (world_right - b.x, host_top - top)
    }
}

#[cfg(test)]
mod tests;
