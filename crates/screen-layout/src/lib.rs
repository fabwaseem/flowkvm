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
#[serde(default)]
pub struct LayoutOptions {
    /// Pixels near each corner of a monitor edge where no transition fires.
    pub corner_dead_zone: i32,
    /// Max world-space gap/overlap between two edges still considered touching.
    pub adjacency_tolerance: i32,
    /// How far inside the entry edge the cursor is placed after a transition.
    pub entry_inset: i32,
    /// Also cross to a screen that lines up across a gap (the nearest one in that direction),
    /// not only to screens whose edges touch.
    pub cross_gaps: bool,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            corner_dead_zone: 0,
            adjacency_tolerance: 8,
            entry_inset: 1,
            cross_gaps: false,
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
    /// The same point in world coordinates.
    pub wx: i32,
    pub wy: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveOutcome {
    Moved { x: i32, y: i32 },
    Transition(Transition),
}

/// [`Layout::move_remote_world`] result: the new position in local and world coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldMove {
    Moved { x: i32, y: i32, wx: i32, wy: i32 },
    Transition(Transition),
}

/// The complete arrangement used by the router.
///
/// Each monitor has a rectangle in world space. By default it is the monitor's local rectangle
/// moved by its machine's offset; [`Layout::place_monitor`] can put a monitor anywhere and at
/// another size (screens of a remote PC arranged one by one, at a common scale). The cursor of
/// a remote machine is tracked in world coordinates and converted to that machine's local
/// coordinates per monitor, so different scales never lose motion to rounding.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    machines: Vec<MachineScreens>,
    placed: Vec<Vec<Option<Rect>>>,
    disabled: Vec<(MachineIdx, usize, Side)>,
    pub options: LayoutOptions,
}

impl Layout {
    pub fn new(machines: Vec<MachineScreens>, options: LayoutOptions) -> Self {
        let placed = machines
            .iter()
            .map(|m| vec![None; m.monitors.len()])
            .collect();
        Self {
            machines,
            placed,
            disabled: Vec::new(),
            options,
        }
    }

    /// Place monitor `mon` of machine `m` at `world` (position and size in world units).
    pub fn place_monitor(&mut self, m: MachineIdx, mon: usize, world: Rect) {
        if let Some(slot) = self.placed.get_mut(m as usize).and_then(|v| v.get_mut(mon)) {
            if world.w > 0 && world.h > 0 {
                *slot = Some(world);
            }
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
        if let Some(Some(r)) = self.placed.get(m as usize).and_then(|v| v.get(mon)) {
            return *r;
        }
        let ms = &self.machines[m as usize];
        ms.monitors[mon].rect.offset(ms.offset.0, ms.offset.1)
    }

    /// Bounding box of everything placed (world).
    pub fn world_bounds(&self) -> Option<Rect> {
        (0..self.machines.len())
            .flat_map(|m| (0..self.machines[m].monitors.len()).map(move |i| (m as MachineIdx, i)))
            .map(|(m, i)| self.world_rect(m, i))
            .reduce(|a, b| a.union(&b))
    }

    /// World → local coordinates on one monitor (clamped to it).
    pub fn to_local(&self, m: MachineIdx, mon: usize, wx: i32, wy: i32) -> (i32, i32) {
        let l = self.machines[m as usize].monitors[mon].rect;
        let w = self.world_rect(m, mon);
        l.clamp(
            scale_coord(wx, w.x, w.w, l.x, l.w),
            scale_coord(wy, w.y, w.h, l.y, l.h),
        )
    }

    /// Local → world coordinates on one monitor.
    pub fn to_world(&self, m: MachineIdx, mon: usize, x: i32, y: i32) -> (i32, i32) {
        let l = self.machines[m as usize].monitors[mon].rect;
        let w = self.world_rect(m, mon);
        (
            scale_coord(x, l.x, l.w, w.x, w.w),
            scale_coord(y, l.y, l.h, w.y, w.h),
        )
    }

    /// World position of a local point of machine `m` (nearest monitor).
    pub fn world_of_local(&self, m: MachineIdx, x: i32, y: i32) -> Option<(i32, i32)> {
        let mon = self.nearest_monitor(m, x, y)?;
        let (cx, cy) = self.machines[m as usize].monitors[mon].rect.clamp(x, y);
        Some(self.to_world(m, mon, cx, cy))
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

    /// Monitor of machine `m` nearest to world point (x, y).
    fn nearest_world_monitor(&self, m: MachineIdx, x: i32, y: i32) -> Option<usize> {
        let ms = self.machines.get(m as usize)?;
        (0..ms.monitors.len()).min_by_key(|&i| self.world_rect(m, i).distance_sq(x, y))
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

    /// Machines that have screens, ordered as they are arranged: left to right, then top to
    /// bottom (by the top-left corner of their leftmost screen). Numbers PCs for hotkeys.
    pub fn order_left_to_right(&self) -> Vec<MachineIdx> {
        let mut v: Vec<(i32, i32, MachineIdx)> = (0..self.machines.len())
            .filter_map(|m| {
                let n = self.machines[m].monitors.len();
                (0..n)
                    .map(|i| self.world_rect(m as MachineIdx, i))
                    .map(|r| (r.x, r.y))
                    .min()
                    .map(|(x, y)| (x, y, m as MachineIdx))
            })
            .collect();
        v.sort();
        v.into_iter().map(|(_, _, m)| m).collect()
    }

    /// Where the pointer lands when jumping straight to machine `m`: the center of its
    /// primary screen.
    pub fn jump_target(&self, m: MachineIdx) -> Option<Transition> {
        let ms = self.machines.get(m as usize)?;
        let p = ms.primary()?;
        let mon = ms.monitors.iter().position(|x| x.id == p.id)?;
        let (x, y) = (p.rect.x + p.rect.w / 2, p.rect.y + p.rect.h / 2);
        let (wx, wy) = self.to_world(m, mon, x, y);
        Some(Transition {
            to_machine: m,
            to_monitor: mon,
            x,
            y,
            wx,
            wy,
        })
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

    fn entry(&self, ti: MachineIdx, tmi: usize, side: Side, along: i32) -> Transition {
        let t = self.world_rect(ti, tmi);
        let inset = self.options.entry_inset.max(0);
        let (wx, wy) = match side {
            Side::Right => (t.x + inset, along),
            Side::Left => (t.right() - 1 - inset, along),
            Side::Bottom => (along, t.y + inset),
            Side::Top => (along, t.bottom() - 1 - inset),
        };
        let (wx, wy) = t.clamp(wx, wy);
        let (x, y) = self.to_local(ti, tmi, wx, wy);
        Transition {
            to_machine: ti,
            to_monitor: tmi,
            x,
            y,
            wx,
            wy,
        }
    }

    /// Find what lies across `side` of monitor `mon` of machine `m` at world coordinate `along`
    /// (y for left/right, x for top/bottom). Returns the target in its local coordinates.
    ///
    /// Targets are other machines' monitors and, for a remote machine, its own other monitors
    /// (they may be arranged apart from each other). The host's own monitors are left to the
    /// operating system.
    pub fn link_at(&self, m: MachineIdx, mon: usize, side: Side, along: i32) -> Option<Transition> {
        if self.is_disabled(m, mon, side) {
            return None;
        }
        let src = self.world_rect(m, mon);
        if self.in_dead_zone(&src, side, along) {
            return None;
        }
        let tol = self.options.adjacency_tolerance.max(0);
        // Nearest monitor across this edge whose span contains `along`.
        let mut best: Option<(i32, MachineIdx, usize)> = None;
        for (ti, tm) in self.machines.iter().enumerate() {
            let ti = ti as MachineIdx;
            for tmi in 0..tm.monitors.len() {
                if ti == m && tmi == mon {
                    continue;
                }
                let t = self.world_rect(ti, tmi);
                let within = match side {
                    Side::Left | Side::Right => along >= t.y && along < t.bottom(),
                    Side::Top | Side::Bottom => along >= t.x && along < t.right(),
                };
                if !within {
                    continue;
                }
                // Signed gap between the two edges (negative: they overlap slightly).
                let gap = match side {
                    Side::Right => t.x - src.right(),
                    Side::Left => src.x - t.right(),
                    Side::Bottom => t.y - src.bottom(),
                    Side::Top => src.y - t.bottom(),
                };
                if gap < -tol {
                    continue; // behind or overlapping this edge
                }
                if gap > tol && !self.options.cross_gaps {
                    continue;
                }
                if best.is_none_or(|(g, _, _)| gap < g) {
                    best = Some((gap, ti, tmi));
                }
            }
        }
        let (_, ti, tmi) = best?;
        if ti == m && m == HOST {
            return None; // the host's own screen is nearer: the OS handles that
        }
        if self.is_disabled(ti, tmi, side.opposite()) {
            return None;
        }
        Some(self.entry(ti, tmi, side, along))
    }

    /// Host-local edge check. Windows clamps the real cursor, so a transition fires when `pt`
    /// sits on the outermost pixel of a linked side and the motion is not moving away from it.
    pub fn local_edge_transition(
        &self,
        m: MachineIdx,
        prev: (i32, i32),
        pt: (i32, i32),
    ) -> Option<Transition> {
        // Windows reports the position *before* clipping it to the screens: pushing past an
        // edge gives a point outside every monitor (y = 2161 under a screen ending at 2159).
        // Use the monitor the cursor was on and put the point on its edge.
        let (mon, (x, y)) = match self.monitor_at(m, pt.0, pt.1) {
            Some(i) => (i, pt),
            None => {
                let i = self
                    .monitor_at(m, prev.0, prev.1)
                    .or_else(|| self.nearest_monitor(m, pt.0, pt.1))?;
                (
                    i,
                    self.machines[m as usize].monitors[i].rect.clamp(pt.0, pt.1),
                )
            }
        };
        let r = self.machines[m as usize].monitors[mon].rect;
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
            // Another local monitor continues past this edge: the OS will move there itself.
            if self.monitor_at(m, beyond.0, beyond.1).is_some() {
                continue;
            }
            let (wx, wy) = self.to_world(m, mon, x, y);
            let along = match side {
                Side::Left | Side::Right => wy,
                Side::Top | Side::Bottom => wx,
            };
            if let Some(t) = self.link_at(m, mon, side, along) {
                return Some(t);
            }
        }
        None
    }

    /// Advance the cursor of machine `m` (local coordinates) by a world-space delta.
    pub fn move_remote(&self, m: MachineIdx, pos: (i32, i32), delta: (i32, i32)) -> MoveOutcome {
        let Some(w) = self.world_of_local(m, pos.0, pos.1) else {
            return MoveOutcome::Moved { x: pos.0, y: pos.1 };
        };
        match self.move_remote_world(m, w, delta) {
            WorldMove::Moved { x, y, .. } => MoveOutcome::Moved { x, y },
            WorldMove::Transition(t) => MoveOutcome::Transition(t),
        }
    }

    /// Advance the cursor of machine `m`, tracked in world coordinates, by a delta. Motion is
    /// applied per axis (x first) so that diagonal motion along an edge behaves predictably.
    pub fn move_remote_world(
        &self,
        m: MachineIdx,
        pos: (i32, i32),
        delta: (i32, i32),
    ) -> WorldMove {
        let Some(mut mon) = self.nearest_world_monitor(m, pos.0, pos.1) else {
            return WorldMove::Moved {
                x: pos.0,
                y: pos.1,
                wx: pos.0,
                wy: pos.1,
            };
        };
        let mut p = self.world_rect(m, mon).clamp(pos.0, pos.1);
        for axis in 0..2 {
            let d = if axis == 0 { delta.0 } else { delta.1 };
            if d == 0 {
                continue;
            }
            match self.step_axis(m, mon, p, d, axis == 0) {
                Ok((np, nm)) => {
                    p = np;
                    mon = nm;
                }
                Err(t) => return WorldMove::Transition(t),
            }
        }
        let (x, y) = self.to_local(m, mon, p.0, p.1);
        WorldMove::Moved {
            x,
            y,
            wx: p.0,
            wy: p.1,
        }
    }

    fn step_axis(
        &self,
        m: MachineIdx,
        mon: usize,
        p: (i32, i32),
        d: i32,
        horizontal: bool,
    ) -> Result<((i32, i32), usize), Transition> {
        let r = self.world_rect(m, mon);
        let q = if horizontal {
            (p.0.saturating_add(d), p.1)
        } else {
            (p.0, p.1.saturating_add(d))
        };
        if r.contains(q.0, q.1) {
            return Ok((q, mon));
        }
        let side = match (horizontal, d > 0) {
            (true, true) => Side::Right,
            (true, false) => Side::Left,
            (false, true) => Side::Bottom,
            (false, false) => Side::Top,
        };
        let along = if horizontal { p.1 } else { p.0 };
        if let Some(t) = self.link_at(m, mon, side, along) {
            if t.to_machine == m {
                // Onto another screen of the same machine: keep the rest of the motion.
                let tr = self.world_rect(m, t.to_monitor);
                let np = match side {
                    Side::Right => (tr.x + (q.0 - r.right()), along),
                    Side::Left => (tr.right() - 1 - (r.x - 1 - q.0), along),
                    Side::Bottom => (along, tr.y + (q.1 - r.bottom())),
                    Side::Top => (along, tr.bottom() - 1 - (r.y - 1 - q.1)),
                };
                return Ok((tr.clamp(np.0, np.1), t.to_monitor));
            }
            return Err(t);
        }
        Ok((r.clamp(q.0, q.1), mon))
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

/// Map `v` from the span (from0, from_len) to the span (to0, to_len), rounding down.
fn scale_coord(v: i32, from0: i32, from_len: i32, to0: i32, to_len: i32) -> i32 {
    if from_len == to_len || from_len <= 0 {
        return to0 + (v - from0);
    }
    to0 + ((v - from0) as i64 * to_len as i64).div_euclid(from_len as i64) as i32
}

#[cfg(test)]
mod tests;
