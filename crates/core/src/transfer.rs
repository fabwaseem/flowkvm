//! Pictures and files on the shared clipboard.
//!
//! Text goes over the input session as before (small, works with every version). Pictures and
//! files can be megabytes or gigabytes, so they travel over a **second TLS connection** between
//! the same two PCs ("transfer link"), authenticated exactly like the input session. Input
//! never waits behind a file.
//!
//! Sending: when the local clipboard holds a picture or files, every connected peer that has a
//! transfer link gets a `ClipOffer` (what follows: entries and sizes) then `ClipChunk`s then
//! `ClipDone`. A newer clipboard change cancels an unfinished transfer (`ClipCancel`).
//!
//! Receiving: every path is validated (relative, no `..`, no drive letters or reserved names),
//! sizes must match the offer exactly, and data goes into a private folder under the temp
//! directory. Only when everything arrived is the local clipboard set: pictures as image data,
//! files as an Explorer file list pointing at the received copies, so Ctrl+V works as usual.

use crate::config::Config;
use crate::platform::Platform;
use crate::status::{EngineEvent, StatusHub};
use flowkvm_input_windows::{ClipLimits, ClipboardContent, VirtualEntry, VirtualSource};
use flowkvm_networking::framed::{FrameReader, FrameWriter};
use flowkvm_protocol::{
    cancel_reason, ClipEntry, ClipKind, ClipOffer, Message, FETCH_ALL, MAX_CHUNK_BYTES,
    MAX_CLIP_ENTRIES, MAX_CLIP_PATH_BYTES, MAX_PAYLOAD,
};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

/// First FlowKVM version that understands transfer links.
pub const MIN_PEER_VERSION: (u32, u32, u32) = (0, 3, 0);
/// First version that fetches copied files only when they are pasted (ClipAnnounce).
pub const LAZY_PEER_VERSION: (u32, u32, u32) = (0, 6, 0);
/// Received transfers kept on disk (older ones are deleted).
const KEEP_RECEIVED: usize = 5;
/// Received transfers older than this are deleted at start.
const MAX_AGE: Duration = Duration::from_secs(24 * 3600);
const RECENT_VIEWS: usize = 6;

/// Does a peer reporting `version` support transfer links?
pub fn peer_supports_transfer(version: &str) -> bool {
    parse_version(version) >= MIN_PEER_VERSION
}

/// Does a peer reporting `version` fetch files on paste?
pub fn peer_supports_lazy(version: &str) -> bool {
    parse_version(version) >= LAZY_PEER_VERSION
}

/// Does a peer reporting `version` share its microphone (and understand the request)?
pub fn peer_supports_mic(version: &str) -> bool {
    parse_version(version) >= (0, 9, 3)
}

/// Does a peer reporting `version` take sound on the transfer link?
pub fn peer_supports_audio(version: &str) -> bool {
    parse_version(version) >= (0, 7, 0)
}

fn parse_version(version: &str) -> (u32, u32, u32) {
    let mut it = version
        .trim()
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u32>().unwrap_or(0));
    (
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Send,
    Receive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferState {
    Active,
    Done,
    Cancelled,
    Failed,
}

/// One transfer, for the UI.
#[derive(Debug, Clone, Serialize)]
pub struct TransferView {
    pub key: String,
    pub direction: Direction,
    pub peer: String,
    pub kind: ClipKind,
    /// "Screenshot.png", "report.pdf", "3 files"…
    pub label: String,
    pub done: u64,
    pub total: u64,
    pub state: TransferState,
    pub error: Option<String>,
    pub ended_secs_ago: Option<u64>,
    /// Fetched when pasted (0.6+): the data went where it was pasted, not to the inbox.
    pub on_paste: bool,
    /// Received files: the first one where it was saved (to show it in its folder).
    pub saved: Option<String>,
    #[serde(skip)]
    ended: Option<Instant>,
}

impl TransferView {
    /// Shown as a progress card. Copied pictures just arrive on the other PC's clipboard, so
    /// they get a card only when something went wrong.
    pub fn has_card(&self) -> bool {
        self.kind != ClipKind::Image
            || matches!(self.state, TransferState::Failed | TransferState::Cancelled)
    }
}

/// Something to send: the offer plus where each file's bytes come from.
pub struct Outgoing {
    pub offer: ClipOffer,
    /// One per non-folder entry, in order.
    sources: Vec<Source>,
    label: String,
}

enum Source {
    Memory(Arc<Vec<u8>>),
    File(PathBuf),
}

enum LinkCmd {
    Send(Arc<Outgoing>),
    Cancel {
        id: u64,
        reason: u8,
    },
    /// Tell the peer files are available on request.
    Announce(Arc<Outgoing>),
    /// Sound for the peer (dropped when the link is busy).
    Audio {
        rate: u32,
        channels: u8,
        pcm: Vec<u8>,
    },
    /// Ask the peer to send its microphone, or to stop.
    MicControl(bool),
    /// This PC's microphone, for the peer that asked for it.
    MicAudio {
        rate: u32,
        channels: u8,
        pcm: Vec<u8>,
    },
    /// Ask the peer to send its camera, or to stop.
    CamControl(bool),
    /// One frame of this PC's camera, for the peer that asked for it.
    CamFrame {
        width: u16,
        height: u16,
        jpeg: Vec<u8>,
    },
    /// The peer asked for an entry (or everything) of what we announced.
    Serve {
        id: u64,
        index: u32,
    },
    /// Ask the peer for an entry of what it announced.
    Fetch {
        id: u64,
        index: u32,
    },
}

struct Link {
    tx: mpsc::Sender<LinkCmd>,
    generation: u64,
    /// The peer fetches files on paste (0.6+).
    lazy: bool,
    /// The peer takes sound on this link (0.7+).
    audio: bool,
    /// The peer shares its microphone and understands the request (0.9.3+).
    mic: bool,
    /// The peer asked for this PC's microphone.
    mic_wanted: bool,
    /// The peer asked for this PC's camera.
    cam_wanted: bool,
}

/// One pending fetch on the receiving side: data for the reader that asked for it.
type PartTx = mpsc::Sender<Result<Vec<u8>, String>>;
/// (peer, transfer id, entry index).
type PartKey = ([u8; 16], u64, u32);

pub struct Transfers {
    /// Someone is using another PC right now (keyboard and mouse traffic is flowing): files
    /// go slower so input stays instant. Set by the engine.
    pub input_busy: std::sync::atomic::AtomicBool,
    /// Received transfers the user cancelled (ids).
    cancelled_in: Mutex<HashSet<u64>>,
    platform: Arc<dyn Platform>,
    hub: Arc<StatusHub>,
    cfg: Arc<RwLock<Config>>,
    links: Mutex<HashMap<[u8; 16], Link>>,
    /// Newest outgoing transfer id; older unfinished ones are cancelled.
    latest_out: AtomicU64,
    /// Files sent on purpose ("Send to PC"): never superseded by a newer copy.
    sends: Mutex<HashSet<u64>>,
    next_id: AtomicU64,
    next_link: AtomicU64,
    /// Outgoing ids a receiver refused (stop streaming them).
    refused: Mutex<HashSet<(u64, [u8; 16])>>,
    views: Mutex<VecDeque<TransferView>>,
    last_emit: Mutex<Instant>,
    inbox: PathBuf,
    /// Hash of the picture/file list last sent or received: an unchanged clipboard (or our
    /// own write coming back) is not sent again.
    last_hash: AtomicU64,
    /// This PC's microphone, recording while a peer wants it.
    mic_capture: Mutex<Option<Box<dyn Send>>>,
    /// Peers this PC asked for their microphone.
    mic_asked: Mutex<HashSet<[u8; 16]>>,
    /// This PC's camera, capturing while a peer wants it.
    cam_capture: Mutex<Option<Box<dyn Send>>>,
    /// Peers this PC asked for their camera.
    cam_asked: Mutex<HashSet<[u8; 16]>>,
    /// The files last announced to lazy peers, kept to serve their fetches.
    announced: Mutex<Option<Arc<Outgoing>>>,
    /// Receiving: fetches in progress, by (peer, transfer id, entry index).
    parts: Mutex<HashMap<PartKey, PartTx>>,
    /// Receiving: what each peer announced last (offer, label, peer name), for progress.
    offers: Mutex<HashMap<[u8; 16], (ClipOffer, String, String)>>,
}

fn content_hash(c: &ClipboardContent) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match c {
        ClipboardContent::Text(t) => t.hash(&mut h),
        ClipboardContent::Html { text, html } => (text, html).hash(&mut h),
        ClipboardContent::Image { png, .. } => png.hash(&mut h),
        ClipboardContent::Files(p) => p.hash(&mut h),
    }
    h.finish() | 1
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Transfers {
    pub fn new(
        platform: Arc<dyn Platform>,
        hub: Arc<StatusHub>,
        cfg: Arc<RwLock<Config>>,
    ) -> Arc<Self> {
        Self::with_inbox(
            platform,
            hub,
            cfg,
            std::env::temp_dir().join("FlowKVM").join("Received"),
        )
    }

    pub fn with_inbox(
        platform: Arc<dyn Platform>,
        hub: Arc<StatusHub>,
        cfg: Arc<RwLock<Config>>,
        inbox: PathBuf,
    ) -> Arc<Self> {
        let t = Arc::new(Self {
            input_busy: std::sync::atomic::AtomicBool::new(false),
            cancelled_in: Mutex::new(HashSet::new()),
            platform,
            hub,
            cfg,
            links: Mutex::new(HashMap::new()),
            latest_out: AtomicU64::new(0),
            sends: Mutex::new(HashSet::new()),
            // Unique across restarts, so received folders never collide.
            next_id: AtomicU64::new(now_ms() << 8),
            next_link: AtomicU64::new(1),
            refused: Mutex::new(HashSet::new()),
            views: Mutex::new(VecDeque::new()),
            last_emit: Mutex::new(Instant::now()),
            inbox,
            last_hash: AtomicU64::new(0),
            announced: Mutex::new(None),
            mic_capture: Mutex::new(None),
            mic_asked: Mutex::new(HashSet::new()),
            cam_capture: Mutex::new(None),
            cam_asked: Mutex::new(HashSet::new()),
            parts: Mutex::new(HashMap::new()),
            offers: Mutex::new(HashMap::new()),
        });
        t.clean_inbox(true);
        t
    }

    pub fn inbox(&self) -> &Path {
        &self.inbox
    }

    /// PCs with a live transfer link.
    pub fn link_count(&self) -> usize {
        self.links.lock().len()
    }

    pub fn views(&self) -> Vec<TransferView> {
        self.views
            .lock()
            .iter()
            .map(|v| TransferView {
                ended_secs_ago: v.ended.map(|e| e.elapsed().as_secs()),
                ..v.clone()
            })
            .collect()
    }

    /// Clipboard reading limits for the current settings.
    pub fn limits(&self) -> ClipLimits {
        let c = self.cfg.read();
        ClipLimits {
            max_text_bytes: c.clipboard.max_bytes,
            max_image_bytes: (self.max_bytes()).min(256 << 20) as usize,
            images: c.clipboard.images,
            files: c.clipboard.files,
        }
    }

    fn max_bytes(&self) -> u64 {
        self.cfg
            .read()
            .clipboard
            .max_transfer_mb
            .saturating_mul(1 << 20)
    }

    /* ─────────────────────────── views ─────────────────────────── */

    fn view_upsert(&self, v: TransferView) {
        let mut views = self.views.lock();
        if let Some(e) = views.iter_mut().find(|x| x.key == v.key) {
            *e = v;
        } else {
            views.push_front(v);
            while views.len() > RECENT_VIEWS {
                views.pop_back();
            }
        }
        drop(views);
        self.hub.emit(EngineEvent::Status);
    }

    fn view_update(&self, key: &str, f: impl FnOnce(&mut TransferView)) {
        let ended = {
            let mut views = self.views.lock();
            let Some(v) = views.iter_mut().find(|x| x.key == key) else {
                return;
            };
            f(v);
            if v.state != TransferState::Active && v.ended.is_none() {
                v.ended = Some(Instant::now());
                true
            } else {
                false
            }
        };
        // Progress: at most ~8 UI refreshes a second; state changes always.
        let mut last = self.last_emit.lock();
        if ended || last.elapsed() > Duration::from_millis(120) {
            *last = Instant::now();
            drop(last);
            self.hub.emit(EngineEvent::Status);
        }
    }

    /* ─────────────────────────── sending ─────────────────────────── */

    /// Send sound to the PCs that take it (skipped when a link is busy; silence isn't sent).
    pub fn send_audio(&self, rate: u32, channels: u16, samples: &[i16]) {
        if samples.iter().all(|&s| s.unsigned_abs() < 8) {
            return;
        }
        let mut pcm = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            pcm.extend_from_slice(&s.to_le_bytes());
        }
        for l in self.links.lock().values().filter(|l| l.audio) {
            for chunk in pcm.chunks(flowkvm_protocol::MAX_AUDIO_BYTES & !3) {
                let _ = l.tx.try_send(LinkCmd::Audio {
                    rate,
                    channels: channels.min(8) as u8,
                    pcm: chunk.to_vec(),
                });
            }
        }
    }

    /// Use the microphone of PC `from` here (None: none). Asks that PC to send it and tells
    /// any other one to stop; repeated calls only send what changed (links that came back
    /// are asked again).
    pub fn use_mic_from(&self, from: Option<[u8; 16]>) {
        let links: Vec<([u8; 16], mpsc::Sender<LinkCmd>)> = self
            .links
            .lock()
            .iter()
            .filter(|(_, l)| l.mic)
            .map(|(id, l)| (*id, l.tx.clone()))
            .collect();
        let mut asked = self.mic_asked.lock();
        asked.retain(|id| links.iter().any(|(l, _)| l == id));
        for (id, tx) in links {
            let want = from == Some(id);
            if want != asked.contains(&id) && tx.try_send(LinkCmd::MicControl(want)).is_ok() {
                if want {
                    asked.insert(id);
                } else {
                    asked.remove(&id);
                }
            }
        }
    }

    /// Use the camera of PC `from` here (None: none), like [`Self::use_mic_from`].
    pub fn use_cam_from(&self, from: Option<[u8; 16]>) {
        let links: Vec<([u8; 16], mpsc::Sender<LinkCmd>)> = self
            .links
            .lock()
            .iter()
            .filter(|(_, l)| l.mic)
            .map(|(id, l)| (*id, l.tx.clone()))
            .collect();
        let mut asked = self.cam_asked.lock();
        asked.retain(|id| links.iter().any(|(l, _)| l == id));
        for (id, tx) in links {
            let want = from == Some(id);
            if want != asked.contains(&id) && tx.try_send(LinkCmd::CamControl(want)).is_ok() {
                if want {
                    asked.insert(id);
                } else {
                    asked.remove(&id);
                }
            }
        }
    }

    /// Capture this PC's camera while some peer wants it.
    fn update_cam_capture(self: &Arc<Self>) {
        let wanted = self.links.lock().values().any(|l| l.cam_wanted);
        let mut cap = self.cam_capture.lock();
        if wanted && cap.is_none() {
            let me = Arc::downgrade(self);
            *cap = self.platform.start_cam_capture(Box::new(move |w, h, jpeg| {
                if jpeg.len() > flowkvm_protocol::MAX_CAM_FRAME_BYTES {
                    return; // a very detailed frame: skip it
                }
                if let Some(t) = me.upgrade() {
                    for l in t.links.lock().values().filter(|l| l.cam_wanted) {
                        let _ = l.tx.try_send(LinkCmd::CamFrame {
                            width: w,
                            height: h,
                            jpeg: jpeg.clone(),
                        });
                    }
                }
            }));
            if cap.is_none() {
                tracing::warn!("couldn't capture the camera");
            }
        } else if !wanted && cap.is_some() {
            *cap = None;
            tracing::info!("stopped sharing the camera");
        }
    }

    /// Record this PC's microphone while some peer wants it.
    fn update_mic_capture(self: &Arc<Self>) {
        let wanted = self.links.lock().values().any(|l| l.mic_wanted);
        let mut cap = self.mic_capture.lock();
        if wanted && cap.is_none() {
            let me = Arc::downgrade(self);
            *cap = self
                .platform
                .start_mic_capture(Box::new(move |rate, ch, s| {
                    if let Some(t) = me.upgrade() {
                        t.send_mic(rate, ch, s);
                    }
                }));
            if cap.is_some() {
                tracing::info!("sharing this PC's microphone");
            } else {
                tracing::warn!("couldn't record the microphone");
            }
        } else if !wanted && cap.is_some() {
            *cap = None;
            tracing::info!("stopped sharing the microphone");
        }
    }

    fn send_mic(&self, rate: u32, channels: u16, samples: &[i16]) {
        let mut pcm = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            pcm.extend_from_slice(&s.to_le_bytes());
        }
        for l in self.links.lock().values().filter(|l| l.mic_wanted) {
            for chunk in pcm.chunks(flowkvm_protocol::MAX_AUDIO_BYTES & !3) {
                let _ = l.tx.try_send(LinkCmd::MicAudio {
                    rate,
                    channels: channels.min(8) as u8,
                    pcm: chunk.to_vec(),
                });
            }
        }
    }

    /// While someone uses another PC, keep files to about 12 MB/s so keyboard and mouse
    /// traffic is never stuck behind them; at full speed otherwise.
    async fn pace(&self, bytes: usize) {
        const BUSY_RATE: f64 = 12.0 * 1024.0 * 1024.0;
        if self.input_busy.load(Relaxed) {
            tokio::time::sleep(Duration::from_secs_f64(bytes as f64 / BUSY_RATE)).await;
        } else {
            // Let input frames on other connections go out between chunks.
            tokio::task::yield_now().await;
        }
    }

    /// Stop a transfer shown in the corner ("Cancel"): sending stops, a receiving transfer
    /// is dropped and the other PC is told.
    pub fn cancel(&self, key: &str) {
        if let Some(rest) = key.strip_prefix("out-") {
            if let Some((id, peer)) = rest.split_once('-') {
                if let (Ok(id), Some(peer)) =
                    (id.parse::<u64>(), flowkvm_security::unhex::<16>(peer))
                {
                    self.refused.lock().insert((id, peer));
                    self.view_update(key, |v| v.state = TransferState::Cancelled);
                }
            }
        } else if let Some(id) = key.strip_prefix("in-").and_then(|i| i.parse::<u64>().ok()) {
            self.cancelled_in.lock().insert(id);
            let links: Vec<mpsc::Sender<LinkCmd>> =
                self.links.lock().values().map(|l| l.tx.clone()).collect();
            for tx in links {
                let _ = tx.try_send(LinkCmd::Cancel {
                    id,
                    reason: cancel_reason::REFUSED,
                });
            }
            let peers: Vec<[u8; 16]> = self
                .parts
                .lock()
                .keys()
                .filter(|(_, i, _)| *i == id)
                .map(|(p, _, _)| *p)
                .collect();
            for p in peers {
                self.fail_parts(p, Some(id), "cancelled");
            }
            self.view_update(key, |v| v.state = TransferState::Cancelled);
        }
    }

    /// A newer copy replaced this transfer (files sent on purpose are never replaced).
    fn superseded(&self, id: u64) -> bool {
        self.latest_out.load(Relaxed) != id && !self.sends.lock().contains(&id)
    }

    /// Send files or folders to connected PCs right away ("Send to PC"): one PC (hex id) or
    /// every connected one. They are saved in that PC's chosen folder (Downloads by default).
    /// Blocking (walks folders). Returns how many PCs they go to.
    pub fn send_files(&self, paths: Vec<PathBuf>, to: Option<[u8; 16]>) -> Result<usize, String> {
        if paths.is_empty() {
            return Err("Nothing to send.".into());
        }
        let id = self.next_id.fetch_add(1, Relaxed);
        let mut out = self
            .build(id, ClipboardContent::Files(paths), u64::MAX)?
            .ok_or("Nothing to send.")?;
        out.offer.text = SEND_MARK.into();
        let out = Arc::new(out);
        {
            let mut s = self.sends.lock();
            if s.len() > 64 {
                s.clear();
            }
            s.insert(id);
        }
        let links: Vec<mpsc::Sender<LinkCmd>> = self
            .links
            .lock()
            .iter()
            .filter(|(peer, _)| to.is_none_or(|t| t == **peer))
            .map(|(_, l)| l.tx.clone())
            .collect();
        if links.is_empty() {
            return Err(if to.is_some() {
                "That PC isn't connected (or can't receive files).".into()
            } else {
                "No PC is connected to send to.".into()
            });
        }
        for tx in &links {
            let _ = tx.try_send(LinkCmd::Send(out.clone()));
        }
        Ok(links.len())
    }

    /// Where received files are saved: the chosen folder, Downloads for files sent on
    /// purpose, or `None` (kept in the temporary inbox, for pasting).
    fn save_dir(&self, sent: bool) -> Option<PathBuf> {
        let chosen = self.cfg.read().clipboard.save_to.trim().to_string();
        if !chosen.is_empty() {
            return Some(PathBuf::from(chosen));
        }
        sent.then(downloads_dir).flatten()
    }

    /// Offer the local clipboard (a picture or files) to every linked peer. Blocking (walks
    /// folders): call from a blocking context.
    pub fn share_local(&self, content: ClipboardContent) {
        let h = content_hash(&content);
        if self.last_hash.swap(h, Relaxed) == h {
            return;
        }
        let id = self.next_id.fetch_add(1, Relaxed);
        // Files wait on this PC until they are pasted on PCs 0.6+: no size limit then (the
        // limit is for things sent the moment they are copied).
        let all_lazy = {
            let l = self.links.lock();
            !l.is_empty() && l.values().all(|l| l.lazy)
        };
        let max = if all_lazy && matches!(content, ClipboardContent::Files(_)) {
            u64::MAX
        } else {
            self.max_bytes()
        };
        let out = match self.build(id, content, max) {
            Ok(Some(o)) => Arc::new(o),
            Ok(None) => return,
            Err(msg) => {
                self.hub.emit(EngineEvent::Notice { message: msg });
                return;
            }
        };
        self.latest_out.store(id, Relaxed);
        // Files wait on the sender until they are pasted (peers 0.6+); pictures go at once.
        let lazy_kind = out.offer.kind == ClipKind::Files;
        *self.announced.lock() = lazy_kind.then(|| out.clone());
        let links: Vec<(mpsc::Sender<LinkCmd>, bool)> = self
            .links
            .lock()
            .values()
            .map(|l| (l.tx.clone(), l.lazy))
            .collect();
        for (tx, lazy) in links {
            // Bounded queue: if a link is backed up, the newest offer still supersedes it.
            let cmd = if lazy && lazy_kind {
                LinkCmd::Announce(out.clone())
            } else {
                LinkCmd::Send(out.clone())
            };
            let _ = tx.try_send(cmd);
        }
    }

    /// `max`: the size limit (files sent on purpose or fetched when pasted have none).
    fn build(
        &self,
        id: u64,
        content: ClipboardContent,
        max: u64,
    ) -> Result<Option<Outgoing>, String> {
        match content {
            ClipboardContent::Text(_) | ClipboardContent::Html { .. } => Ok(None),
            ClipboardContent::Image { png, text } => {
                if png.len() as u64 > max {
                    return Err(format!(
                        "The copied picture ({}) is larger than the {} sharing limit.",
                        fmt_size(png.len() as u64),
                        fmt_size(max)
                    ));
                }
                let size = png.len() as u64;
                Ok(Some(Outgoing {
                    offer: ClipOffer {
                        id,
                        kind: ClipKind::Image,
                        total: size,
                        text: text.unwrap_or_default(),
                        entries: vec![ClipEntry {
                            path: "image.png".into(),
                            size,
                            dir: false,
                        }],
                    },
                    sources: vec![Source::Memory(Arc::new(png))],
                    label: "Picture".into(),
                }))
            }
            ClipboardContent::Files(paths) => {
                let mut entries = Vec::new();
                let mut sources = Vec::new();
                let mut total: u64 = 0;
                for p in &paths {
                    collect(p, None, &mut entries, &mut sources, &mut total, max)?;
                }
                if entries.is_empty() {
                    return Ok(None);
                }
                let offer_bytes: usize =
                    entries.iter().map(|e| e.path.len() + 11).sum::<usize>() + 64;
                if entries.len() > MAX_CLIP_ENTRIES || offer_bytes > MAX_PAYLOAD as usize {
                    return Err(format!(
                        "Too many files to share at once ({}). Copy fewer, or zip them first.",
                        entries.len()
                    ));
                }
                let files = entries.iter().filter(|e| !e.dir).count();
                let label = if paths.len() == 1 {
                    paths[0]
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "1 item".into())
                } else {
                    format!("{} items", paths.len())
                };
                tracing::info!(files, total, "sharing copied files");
                Ok(Some(Outgoing {
                    offer: ClipOffer {
                        id,
                        kind: ClipKind::Files,
                        total,
                        text: String::new(),
                        entries,
                    },
                    sources,
                    label,
                }))
            }
        }
    }

    /* ─────────────────────────── links ─────────────────────────── */

    /// Serve one transfer link until it closes. Called by the host for incoming transfer
    /// connections and by the client for the one it opens.
    pub async fn run_link<R, W>(
        self: Arc<Self>,
        peer_id: [u8; 16],
        peer_name: String,
        peer_version: &str,
        mut r: FrameReader<R>,
        w: FrameWriter<W>,
    ) where
        R: AsyncRead + Unpin + Send,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        // What the peer understands, by its version.
        let lazy = peer_supports_lazy(peer_version);
        let audio = peer_supports_audio(peer_version);
        let mic = peer_supports_mic(peer_version);
        let (tx, rx) = mpsc::channel::<LinkCmd>(8);
        let generation = self.next_link.fetch_add(1, Relaxed);
        self.links.lock().insert(
            peer_id,
            Link {
                tx: tx.clone(),
                generation,
                lazy,
                audio,
                mic,
                mic_wanted: false,
                cam_wanted: false,
            },
        );
        tracing::info!(peer = %peer_name, "transfer link up");
        let writer = tokio::spawn(self.clone().writer(peer_id, peer_name.clone(), w, rx));
        let mut incoming: Option<Incoming> = None;
        loop {
            let frame = match r.read_frame().await {
                Ok(f) => f,
                Err(_) => break,
            };
            match frame.message {
                Message::CamControl(on) => {
                    if let Some(l) = self.links.lock().get_mut(&peer_id) {
                        l.cam_wanted = on;
                    }
                    tracing::info!(peer = %peer_name, on, "camera asked for");
                    let me = self.clone();
                    // Opening a camera takes a moment: not on the link's reader.
                    tokio::task::spawn_blocking(move || me.update_cam_capture());
                }
                Message::CamFrame { jpeg, .. } => {
                    if self.cam_asked.lock().contains(&peer_id) {
                        let p = self.platform.clone();
                        tokio::task::spawn_blocking(move || p.show_cam_frame(&jpeg));
                    }
                }
                Message::MicControl(on) => {
                    if let Some(l) = self.links.lock().get_mut(&peer_id) {
                        l.mic_wanted = on;
                    }
                    tracing::info!(peer = %peer_name, on, "microphone asked for");
                    self.update_mic_capture();
                }
                Message::MicAudio {
                    rate,
                    channels,
                    pcm,
                } => {
                    if self.mic_asked.lock().contains(&peer_id) {
                        let s: Vec<i16> = pcm
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|b| i16::from_le_bytes(*b))
                            .collect();
                        self.platform.play_mic(rate, channels as u16, s);
                    }
                }
                Message::Audio {
                    rate,
                    channels,
                    pcm,
                } => {
                    // Played only while this peer has the pointer.
                    let here = *self.hub.pointer_on.read() == Some(peer_id);
                    if here && self.cfg.read().input.audio_follows_pointer {
                        let s: Vec<i16> = pcm
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|b| i16::from_le_bytes(*b))
                            .collect();
                        self.platform.play_audio(rate, channels as u16, s);
                    }
                }
                Message::ClipOffer(offer) => {
                    if let Some(old) = incoming.take() {
                        self.abort_incoming(old, TransferState::Cancelled, None)
                            .await;
                    }
                    match self.accept_offer(offer, &peer_name) {
                        Ok(inc) => incoming = Some(inc),
                        Err((id, msg)) => {
                            let _ = tx.try_send(LinkCmd::Cancel {
                                id,
                                reason: cancel_reason::REFUSED,
                            });
                            if let Some(m) = msg {
                                self.hub.emit(EngineEvent::Notice { message: m });
                            }
                        }
                    }
                }
                Message::ClipChunk { id, data } => {
                    if self.cancelled_in.lock().remove(&id) {
                        if let Some(inc) = incoming.take() {
                            if inc.id == id {
                                self.abort_incoming(inc, TransferState::Cancelled, None)
                                    .await;
                            } else {
                                incoming = Some(inc);
                            }
                        }
                        continue;
                    }
                    let Some(inc) = incoming.as_mut().filter(|i| i.id == id) else {
                        continue; // chunk of a refused or cancelled transfer
                    };
                    if let Err(e) = inc.write(&data).await {
                        let inc = incoming.take().unwrap();
                        let _ = tx.try_send(LinkCmd::Cancel {
                            id,
                            reason: cancel_reason::FAILED,
                        });
                        self.abort_incoming(inc, TransferState::Failed, Some(e))
                            .await;
                        continue;
                    }
                    let (key, done) = (inc.key.clone(), inc.done);
                    self.view_update(&key, |v| v.done = done);
                }
                Message::ClipDone { id } => {
                    if let Some(inc) = incoming.take() {
                        if inc.id == id {
                            self.finish_incoming(inc, &peer_name).await;
                        } else {
                            incoming = Some(inc);
                        }
                    }
                }
                Message::ClipAnnounce(offer) => {
                    self.on_announce(offer, peer_id, &peer_name, tx.clone());
                }
                Message::ClipFetch { id, index } => {
                    if tx.send(LinkCmd::Serve { id, index }).await.is_err() {
                        break;
                    }
                }
                Message::ClipPart { id, index, data } => {
                    let n = data.len() as u64;
                    let part = self.parts.lock().get(&(peer_id, id, index)).cloned();
                    if let Some(p) = part {
                        // Back-pressure: the paste reads at its own pace.
                        let _ = p.send(Ok(data)).await;
                    }
                    self.lazy_progress(peer_id, id, n);
                }
                Message::ClipPartEnd { id, index } => {
                    self.parts.lock().remove(&(peer_id, id, index));
                }
                Message::ClipCancel { id, reason } => {
                    self.fail_parts(peer_id, Some(id), "the other PC stopped sending");
                    if let Some(inc) = incoming.take() {
                        if inc.id == id {
                            self.abort_incoming(inc, TransferState::Cancelled, None)
                                .await;
                        } else {
                            incoming = Some(inc);
                        }
                    }
                    // The peer refused something we are sending. The sender streams without
                    // waiting for an answer, so it may already have finished: mark it here too.
                    if reason == cancel_reason::REFUSED || reason == cancel_reason::FAILED {
                        self.refused.lock().insert((id, peer_id));
                        self.settle_refused(id, peer_id, &peer_name, true);
                    }
                }
                _ => {}
            }
        }
        if let Some(inc) = incoming.take() {
            self.abort_incoming(inc, TransferState::Failed, Some("connection lost".into()))
                .await;
        }
        self.fail_parts(peer_id, None, "connection lost");
        writer.abort();
        let mut links = self.links.lock();
        if links
            .get(&peer_id)
            .is_some_and(|l| l.generation == generation)
        {
            links.remove(&peer_id);
        }
        drop(links);
        self.mic_asked.lock().remove(&peer_id);
        self.cam_asked.lock().remove(&peer_id);
        self.update_mic_capture();
        self.update_cam_capture();
        tracing::info!(peer = %peer_name, "transfer link down");
    }

    async fn writer<W>(
        self: Arc<Self>,
        peer_id: [u8; 16],
        peer_name: String,
        mut w: FrameWriter<W>,
        mut rx: mpsc::Receiver<LinkCmd>,
    ) where
        W: AsyncWrite + Unpin + Send,
    {
        while let Some(cmd) = rx.recv().await {
            let result = match cmd {
                LinkCmd::Cancel { id, reason } => w
                    .send(&Message::ClipCancel { id, reason })
                    .await
                    .map(|_| ()),
                LinkCmd::Send(out) => self.send_one(&out, peer_id, &peer_name, &mut w).await,
                LinkCmd::Announce(out) => w
                    .send(&Message::ClipAnnounce(out.offer.clone()))
                    .await
                    .map(|_| ()),
                LinkCmd::Fetch { id, index } => {
                    w.send(&Message::ClipFetch { id, index }).await.map(|_| ())
                }
                LinkCmd::Audio {
                    rate,
                    channels,
                    pcm,
                } => w
                    .send(&Message::Audio {
                        rate,
                        channels,
                        pcm,
                    })
                    .await
                    .map(|_| ()),
                LinkCmd::MicControl(on) => w.send(&Message::MicControl(on)).await.map(|_| ()),
                LinkCmd::CamControl(on) => w.send(&Message::CamControl(on)).await.map(|_| ()),
                LinkCmd::CamFrame {
                    width,
                    height,
                    jpeg,
                } => w
                    .send(&Message::CamFrame {
                        width,
                        height,
                        jpeg,
                    })
                    .await
                    .map(|_| ()),
                LinkCmd::MicAudio {
                    rate,
                    channels,
                    pcm,
                } => w
                    .send(&Message::MicAudio {
                        rate,
                        channels,
                        pcm,
                    })
                    .await
                    .map(|_| ()),
                LinkCmd::Serve { id, index } => {
                    self.serve(id, index, peer_id, &peer_name, &mut w).await
                }
            };
            if result.is_err() {
                break;
            }
        }
    }

    async fn send_one<W>(
        &self,
        out: &Outgoing,
        peer_id: [u8; 16],
        peer_name: &str,
        w: &mut FrameWriter<W>,
    ) -> flowkvm_networking::NetResult<()>
    where
        W: AsyncWrite + Unpin + Send,
    {
        let id = out.offer.id;
        if self.superseded(id) {
            return Ok(()); // already superseded before it started
        }
        let key = format!("out-{id}-{}", flowkvm_security::hex(&peer_id));
        self.view_upsert(TransferView {
            key: key.clone(),
            direction: Direction::Send,
            peer: peer_name.to_string(),
            kind: out.offer.kind,
            label: out.label.clone(),
            done: 0,
            total: out.offer.total,
            state: TransferState::Active,
            error: None,
            ended_secs_ago: None,
            on_paste: false,
            saved: None,
            ended: None,
        });
        w.send(&Message::ClipOffer(out.offer.clone())).await?;
        let mut sent: u64 = 0;
        let mut buf = vec![0u8; MAX_CHUNK_BYTES];
        let files = out.offer.entries.iter().filter(|e| !e.dir);
        for (entry, src) in files.zip(&out.sources) {
            let mut left = entry.size;
            let mut file = match src {
                Source::File(p) => match tokio::fs::File::open(p).await {
                    Ok(f) => Some(f),
                    Err(e) => {
                        w.send(&Message::ClipCancel {
                            id,
                            reason: cancel_reason::FAILED,
                        })
                        .await?;
                        self.view_update(&key, |v| {
                            v.state = TransferState::Failed;
                            v.error = Some(format!("Can't read {}: {e}", entry.path));
                        });
                        return Ok(());
                    }
                },
                Source::Memory(_) => None,
            };
            let mut mem_pos = 0usize;
            while left > 0 {
                if self.superseded(id) || self.refused.lock().remove(&(id, peer_id)) {
                    w.send(&Message::ClipCancel {
                        id,
                        reason: cancel_reason::SUPERSEDED,
                    })
                    .await?;
                    self.view_update(&key, |v| v.state = TransferState::Cancelled);
                    return Ok(());
                }
                let want = (left as usize).min(MAX_CHUNK_BYTES);
                let n = match (&mut file, src) {
                    (Some(f), _) => match read_full(f, &mut buf[..want]).await {
                        Ok(n) if n == want => n,
                        _ => {
                            // The file changed size or became unreadable while sending.
                            w.send(&Message::ClipCancel {
                                id,
                                reason: cancel_reason::FAILED,
                            })
                            .await?;
                            self.view_update(&key, |v| {
                                v.state = TransferState::Failed;
                                v.error = Some(format!("{} changed while sending", entry.path));
                            });
                            return Ok(());
                        }
                    },
                    (None, Source::Memory(m)) => {
                        buf[..want].copy_from_slice(&m[mem_pos..mem_pos + want]);
                        mem_pos += want;
                        want
                    }
                    _ => unreachable!("file sources always open a file"),
                };
                self.pace(n).await;
                w.send(&Message::ClipChunk {
                    id,
                    data: buf[..n].to_vec(),
                })
                .await?;
                left -= n as u64;
                sent += n as u64;
                self.view_update(&key, |v| v.done = sent);
            }
        }
        w.send(&Message::ClipDone { id }).await?;
        self.view_update(&key, |v| {
            v.done = v.total;
            v.state = TransferState::Done;
        });
        // A refusal that arrived while the last chunks were going out.
        self.settle_refused(id, peer_id, peer_name, false);
        Ok(())
    }

    /// If `peer` refused outgoing transfer `id` and it has already been sent in full, show it
    /// as refused instead of done. `only_if_done` is set by the reader, which must not touch a
    /// transfer the sender is still streaming (the sender stops it itself).
    fn settle_refused(&self, id: u64, peer_id: [u8; 16], peer: &str, only_if_done: bool) {
        let key = format!("out-{id}-{}", flowkvm_security::hex(&peer_id));
        let done = self
            .views
            .lock()
            .iter()
            .any(|v| v.key == key && v.state == TransferState::Done);
        if !done && only_if_done {
            return;
        }
        if !self.refused.lock().remove(&(id, peer_id)) || !done {
            return;
        }
        self.view_update(&key, |v| {
            v.state = TransferState::Failed;
            v.error = Some(format!(
                "{peer} didn't accept it (too large or couldn't be saved)"
            ));
        });
    }

    /* ─────────────────────────── receiving ─────────────────────────── */

    /* ─────────────────────── files on request (0.6+) ─────────────────────── */

    /// Sending: one entry of an announced transfer (or all of it) for a peer that pasted.
    async fn serve<W>(
        &self,
        id: u64,
        index: u32,
        peer_id: [u8; 16],
        peer_name: &str,
        w: &mut FrameWriter<W>,
    ) -> flowkvm_networking::NetResult<()>
    where
        W: AsyncWrite + Unpin + Send,
    {
        let out = self.announced.lock().clone().filter(|o| o.offer.id == id);
        let Some(out) = out else {
            // Copied over since: what was pasted is no longer available.
            w.send(&Message::ClipCancel {
                id,
                reason: cancel_reason::SUPERSEDED,
            })
            .await?;
            return Ok(());
        };
        if index == FETCH_ALL {
            return self.send_one(&out, peer_id, peer_name, w).await;
        }
        let i = index as usize;
        let Some(entry) = out.offer.entries.get(i).filter(|e| !e.dir) else {
            w.send(&Message::ClipCancel {
                id,
                reason: cancel_reason::FAILED,
            })
            .await?;
            return Ok(());
        };
        let src = out.offer.entries[..i].iter().filter(|e| !e.dir).count();
        let key = format!("out-{id}-{}", flowkvm_security::hex(&peer_id));
        if !self.views.lock().iter().any(|v| v.key == key) {
            self.view_upsert(TransferView {
                key: key.clone(),
                direction: Direction::Send,
                peer: peer_name.to_string(),
                kind: out.offer.kind,
                label: out.label.clone(),
                done: 0,
                total: out.offer.total,
                state: TransferState::Active,
                error: None,
                ended_secs_ago: None,
                on_paste: true,
                saved: None,
                ended: None,
            });
        } else {
            // Pasted again: count from the start.
            self.view_update(&key, |v| {
                if v.state != TransferState::Active {
                    v.state = TransferState::Active;
                    v.done = 0;
                    v.ended = None;
                    v.error = None;
                }
            });
        }
        let mut left = entry.size;
        let mut buf = vec![0u8; MAX_CHUNK_BYTES];
        let mut file = match &out.sources[src] {
            Source::File(p) => match tokio::fs::File::open(p).await {
                Ok(f) => Some(f),
                Err(e) => {
                    w.send(&Message::ClipCancel {
                        id,
                        reason: cancel_reason::FAILED,
                    })
                    .await?;
                    self.view_update(&key, |v| {
                        v.state = TransferState::Failed;
                        v.error = Some(format!("Can't read {}: {e}", entry.path));
                    });
                    return Ok(());
                }
            },
            Source::Memory(_) => None,
        };
        let mut mem_pos = 0usize;
        while left > 0 {
            let want = (left as usize).min(MAX_CHUNK_BYTES);
            let n = match (&mut file, &out.sources[src]) {
                (Some(f), _) => match read_full(f, &mut buf[..want]).await {
                    Ok(n) if n == want => n,
                    _ => {
                        w.send(&Message::ClipCancel {
                            id,
                            reason: cancel_reason::FAILED,
                        })
                        .await?;
                        self.view_update(&key, |v| {
                            v.state = TransferState::Failed;
                            v.error = Some(format!("{} changed while sending", entry.path));
                        });
                        return Ok(());
                    }
                },
                (None, Source::Memory(m)) => {
                    buf[..want].copy_from_slice(&m[mem_pos..mem_pos + want]);
                    mem_pos += want;
                    want
                }
                _ => unreachable!("file sources always open a file"),
            };
            self.pace(n).await;
            w.send(&Message::ClipPart {
                id,
                index,
                data: buf[..n].to_vec(),
            })
            .await?;
            left -= n as u64;
            self.view_update(&key, |v| v.done = (v.done + n as u64).min(v.total));
        }
        w.send(&Message::ClipPartEnd { id, index }).await?;
        self.view_update(&key, |v| {
            if v.done >= v.total {
                v.state = TransferState::Done;
            }
        });
        Ok(())
    }

    /// Receiving: the peer copied files. Put them on this PC's clipboard as files that are
    /// fetched when pasted; where the platform can't do that, fetch them all now.
    fn on_announce(
        self: &Arc<Self>,
        offer: ClipOffer,
        peer_id: [u8; 16],
        peer: &str,
        tx: mpsc::Sender<LinkCmd>,
    ) {
        let id = offer.id;
        let label = match self.check_offer(&offer, peer) {
            Ok(l) => l,
            Err((_, msg)) => {
                if let Some(m) = msg {
                    self.hub.emit(EngineEvent::Notice { message: m });
                }
                return;
            }
        };
        // A new copy replaces the old one: fetches of the old one stop.
        self.fail_parts(peer_id, None, "copied over on the other PC");
        self.offers
            .lock()
            .insert(peer_id, (offer.clone(), label, peer.to_string()));
        let entries: Vec<VirtualEntry> = offer
            .entries
            .iter()
            .map(|e| VirtualEntry {
                path: e.path.clone(),
                size: e.size,
                dir: e.dir,
            })
            .collect();
        let source = Arc::new(LazySource {
            transfers: self.clone(),
            peer_id,
            id,
            tx: tx.clone(),
        });
        // Our own clipboard change must not be sent back.
        self.last_hash.store(id ^ 0x5eed, Relaxed);
        if !self.platform.clipboard_set_virtual(entries, source) {
            let _ = tx.try_send(LinkCmd::Fetch {
                id,
                index: FETCH_ALL,
            });
        } else {
            tracing::info!(%peer, files = offer.entries.len(), "files ready to paste (fetched on paste)");
        }
    }

    /// Receiving: progress of fetched data.
    fn lazy_progress(&self, peer_id: [u8; 16], id: u64, n: u64) {
        let Some((offer, label, peer)) = self
            .offers
            .lock()
            .get(&peer_id)
            .filter(|(o, _, _)| o.id == id)
            .cloned()
        else {
            return;
        };
        let key = format!("in-{id}");
        let exists = self.views.lock().iter().any(|v| v.key == key);
        if !exists {
            self.view_upsert(TransferView {
                key: key.clone(),
                direction: Direction::Receive,
                peer,
                kind: offer.kind,
                label,
                done: 0,
                total: offer.total,
                state: TransferState::Active,
                error: None,
                ended_secs_ago: None,
                on_paste: true,
                saved: None,
                ended: None,
            });
        }
        self.view_update(&key, |v| {
            if v.state != TransferState::Active {
                // Pasted again.
                v.state = TransferState::Active;
                v.done = 0;
                v.ended = None;
            }
            v.done = (v.done + n).min(v.total);
            if v.done >= v.total {
                v.state = TransferState::Done;
            }
        });
    }

    /// Receiving: end fetches in progress (of one transfer, or all from a peer) with an error.
    fn fail_parts(&self, peer_id: [u8; 16], id: Option<u64>, why: &str) {
        let gone: Vec<PartTx> = {
            let mut parts = self.parts.lock();
            let keys: Vec<_> = parts
                .keys()
                .filter(|(p, i, _)| *p == peer_id && id.is_none_or(|x| x == *i))
                .copied()
                .collect();
            keys.into_iter().filter_map(|k| parts.remove(&k)).collect()
        };
        for p in gone {
            let _ = p.try_send(Err(why.to_string()));
        }
    }

    /// The checks every received transfer passes, with its display label.
    fn check_offer(&self, offer: &ClipOffer, peer: &str) -> Result<String, (u64, Option<String>)> {
        let id = offer.id;
        let (images, files) = {
            let c = self.cfg.read();
            (
                c.clipboard.enabled && c.clipboard.images,
                c.clipboard.enabled && c.clipboard.files,
            )
        };
        let allowed = match offer.kind {
            ClipKind::Image => images,
            ClipKind::Files => files,
        };
        if !allowed {
            return Err((id, None));
        }
        // Announced files are fetched only when pasted: no size limit.
        validate_entries(offer).map_err(|e| {
            tracing::warn!(error = %e, %peer, "refusing transfer");
            (id, Some(format!("Refused files from {peer}: {e}")))
        })?;
        Ok(match offer.kind {
            ClipKind::Image => "Picture".to_string(),
            ClipKind::Files => {
                let top: Vec<&str> = offer
                    .entries
                    .iter()
                    .map(|e| e.path.as_str())
                    .filter(|p| !p.contains('/'))
                    .collect();
                if top.len() == 1 {
                    top[0].to_string()
                } else {
                    format!("{} items", top.len())
                }
            }
        })
    }

    fn accept_offer(
        &self,
        offer: ClipOffer,
        peer: &str,
    ) -> Result<Incoming, (u64, Option<String>)> {
        let id = offer.id;
        // Files sent on purpose ("Send to", dragged across the edge) are always accepted:
        // the clipboard switches and size limit are for what is copied.
        let sent = offer.kind == ClipKind::Files && offer.text == SEND_MARK;
        let (images, files) = {
            let c = self.cfg.read();
            (
                c.clipboard.enabled && c.clipboard.images,
                c.clipboard.enabled && c.clipboard.files,
            )
        };
        let allowed = sent
            || match offer.kind {
                ClipKind::Image => images,
                ClipKind::Files => files,
            };
        if !allowed {
            return Err((id, None));
        }
        let max = self.max_bytes();
        if !sent && offer.total > max {
            return Err((
                id,
                Some(format!(
                    "{peer} copied {} — more than this PC's {} sharing limit.",
                    fmt_size(offer.total),
                    fmt_size(max)
                )),
            ));
        }
        validate_entries(&offer).map_err(|e| {
            tracing::warn!(error = %e, %peer, "refusing transfer");
            (id, Some(format!("Refused files from {peer}: {e}")))
        })?;
        self.clean_inbox(false);
        let dir = self.inbox.join(format!("{id:x}"));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return Err((id, Some(format!("Can't save received files: {e}"))));
        }
        let label = match offer.kind {
            ClipKind::Image => "Picture".to_string(),
            ClipKind::Files => {
                let top: Vec<&str> = offer
                    .entries
                    .iter()
                    .map(|e| e.path.as_str())
                    .filter(|p| !p.contains('/'))
                    .collect();
                if top.len() == 1 {
                    top[0].to_string()
                } else {
                    format!("{} items", top.len())
                }
            }
        };
        let key = format!("in-{id}");
        self.view_upsert(TransferView {
            key: key.clone(),
            direction: Direction::Receive,
            peer: peer.to_string(),
            kind: offer.kind,
            label,
            done: 0,
            total: offer.total,
            state: TransferState::Active,
            error: None,
            ended_secs_ago: None,
            on_paste: false,
            saved: None,
            ended: None,
        });
        Ok(Incoming::new(offer, dir, key))
    }

    async fn abort_incoming(&self, inc: Incoming, state: TransferState, error: Option<String>) {
        let (key, dir) = (inc.key.clone(), inc.dir.clone());
        drop(inc); // closes the open file before deleting
        let _ = tokio::fs::remove_dir_all(&dir).await;
        self.view_update(&key, |v| {
            v.state = state;
            v.error = error;
        });
    }

    async fn finish_incoming(&self, mut inc: Incoming, peer: &str) {
        if let Err(e) = inc.finish().await {
            self.abort_incoming(inc, TransferState::Failed, Some(e))
                .await;
            return;
        }
        let key = inc.key.clone();
        let sent = inc.offer.kind == ClipKind::Files && inc.offer.text == SEND_MARK;
        let content = match inc.offer.kind {
            ClipKind::Image => {
                let png = match tokio::fs::read(inc.dir.join("image.png")).await {
                    Ok(p) => p,
                    Err(e) => {
                        self.abort_incoming(inc, TransferState::Failed, Some(e.to_string()))
                            .await;
                        return;
                    }
                };
                let text = (!inc.offer.text.is_empty()).then(|| inc.offer.text.clone());
                // The picture now lives on the clipboard; the file isn't needed.
                let _ = tokio::fs::remove_dir_all(&inc.dir).await;
                ClipboardContent::Image { png, text }
            }
            ClipKind::Files => {
                let mut paths: Vec<PathBuf> = inc
                    .offer
                    .entries
                    .iter()
                    .filter(|e| !e.path.contains('/'))
                    .map(|e| inc.dir.join(&e.path))
                    .collect();
                if let Some(dest) = self.save_dir(sent) {
                    let moved = tokio::task::spawn_blocking({
                        let paths = paths.clone();
                        move || move_all_into(&paths, &dest)
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                    match moved {
                        Ok(p) => {
                            let _ = tokio::fs::remove_dir_all(&inc.dir).await;
                            paths = p;
                        }
                        Err(e) => tracing::warn!(error = %e, "couldn't move received files"),
                    }
                }
                ClipboardContent::Files(paths)
            }
        };
        let what = match &content {
            ClipboardContent::Image { .. } => "A picture".to_string(),
            ClipboardContent::Files(p) if p.len() == 1 => format!(
                "\"{}\"",
                p[0].file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default()
            ),
            ClipboardContent::Files(p) => format!("{} items", p.len()),
            ClipboardContent::Text(_) | ClipboardContent::Html { .. } => String::new(),
        };
        let folder = match &content {
            ClipboardContent::Files(p) => p
                .first()
                .and_then(|f| f.parent())
                .map(|d| d.display().to_string()),
            _ => None,
        };
        let first = match &content {
            ClipboardContent::Files(p) => p.first().map(|f| f.display().to_string()),
            _ => None,
        };
        self.view_update(&key, |v| {
            v.done = v.total;
            v.state = TransferState::Done;
            v.saved = first;
        });
        if sent {
            // Sent on purpose: saved in a folder; the clipboard stays as it was.
            self.hub.emit(EngineEvent::Notice {
                message: format!(
                    "{what} from {peer} saved in {}.",
                    folder.unwrap_or_default()
                ),
            });
            return;
        }
        self.last_hash.store(content_hash(&content), Relaxed);
        self.platform.clipboard_write_content(content);
        self.hub.emit(EngineEvent::Notice {
            message: format!("{what} from {peer} is ready to paste."),
        });
    }

    /// Delete old received transfers: anything past the newest few, and (at start) anything
    /// older than a day.
    fn clean_inbox(&self, by_age: bool) {
        let Ok(rd) = std::fs::read_dir(&self.inbox) else {
            return;
        };
        let mut dirs: Vec<(SystemTime, PathBuf)> = rd
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        dirs.sort_by_key(|d| std::cmp::Reverse(d.0));
        for (i, (t, p)) in dirs.iter().enumerate() {
            let old = by_age && t.elapsed().map(|a| a > MAX_AGE).unwrap_or(false);
            // Keep one slot free for the transfer about to start.
            if i + 1 >= KEEP_RECEIVED || old {
                let _ = std::fs::remove_dir_all(p);
            }
        }
    }
}

async fn read_full(f: &mut tokio::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        let k = f.read(&mut buf[n..]).await?;
        if k == 0 {
            break;
        }
        n += k;
    }
    Ok(n)
}

/// Marks a ClipOffer of files sent on purpose ("Send to PC"), in its text field (unused for
/// files; older versions ignore it and treat it as copied files).
pub const SEND_MARK: &str = "flowkvm:send";

/// The user's Downloads folder.
pub fn downloads_dir() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    let d = PathBuf::from(home).join("Downloads");
    d.is_dir().then_some(d)
}

/// `name`, or `name (2).ext`, `name (3).ext`… whichever doesn't exist in `dir` yet.
pub fn unique_in(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|c| !c.exists())
        .unwrap_or(first)
}

/// Move files and folders into `dest` (renaming on conflicts); copies when `dest` is on
/// another drive. Returns their new paths.
fn move_all_into(paths: &[PathBuf], dest: &Path) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut out = Vec::new();
    for p in paths {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or("bad name")?;
        let target = unique_in(dest, &name);
        if std::fs::rename(p, &target).is_err() {
            copy_tree(p, &target).map_err(|e| format!("{}: {e}", target.display()))?;
        }
        out.push(target);
    }
    Ok(out)
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_tree(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ())
    }
}

/// Walk a copied file or folder into offer entries. Links/junctions are skipped (they could
/// point anywhere, or loop).
fn collect(
    path: &Path,
    prefix: Option<&str>,
    entries: &mut Vec<ClipEntry>,
    sources: &mut Vec<Source>,
    total: &mut u64,
    max: u64,
) -> Result<(), String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| format!("Can't share {}", path.display()))?;
    let rel = match prefix {
        Some(p) => format!("{p}/{name}"),
        None => name,
    };
    if rel.len() > MAX_CLIP_PATH_BYTES {
        return Err(format!("A file path is too long to share: {rel}"));
    }
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("Can't read {}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if entries.len() >= MAX_CLIP_ENTRIES {
        return Err(format!(
            "Too many files to share at once (over {MAX_CLIP_ENTRIES}). Zip them first."
        ));
    }
    if meta.is_dir() {
        entries.push(ClipEntry {
            path: rel.clone(),
            size: 0,
            dir: true,
        });
        let mut children: Vec<PathBuf> = std::fs::read_dir(path)
            .map_err(|e| format!("Can't read {}: {e}", path.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        children.sort();
        for c in children {
            collect(&c, Some(&rel), entries, sources, total, max)?;
        }
    } else {
        *total += meta.len();
        if *total > max {
            return Err(format!(
                "The copied files are larger than the {} sharing limit. Change it in Settings → Clipboard.",
                fmt_size(max)
            ));
        }
        entries.push(ClipEntry {
            path: rel,
            size: meta.len(),
            dir: false,
        });
        sources.push(Source::File(path.to_path_buf()));
    }
    Ok(())
}

/// Reject anything that could write outside the receive folder or confuse Windows.
pub fn validate_entries(offer: &ClipOffer) -> Result<(), String> {
    if offer.entries.is_empty() {
        return Err("empty transfer".into());
    }
    let mut dirs: HashSet<&str> = HashSet::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut sum: u64 = 0;
    for e in &offer.entries {
        if !is_safe_relative(&e.path) {
            return Err(format!("unsafe file name \"{}\"", e.path));
        }
        if !seen.insert(e.path.to_lowercase()) {
            return Err(format!("duplicate entry \"{}\"", e.path));
        }
        // Every parent folder must have been listed before its contents.
        if let Some((parent, _)) = e.path.rsplit_once('/') {
            if !dirs.contains(parent) {
                return Err(format!("\"{}\" arrives before its folder", e.path));
            }
        }
        if e.dir {
            if e.size != 0 {
                return Err("folder with a size".into());
            }
            dirs.insert(&e.path);
        } else {
            sum = sum.checked_add(e.size).ok_or("size overflow")?;
        }
    }
    if sum != offer.total {
        return Err("sizes don't add up".into());
    }
    if offer.kind == ClipKind::Image
        && (offer.entries.len() != 1
            || offer.entries[0].path != "image.png"
            || offer.entries[0].dir)
    {
        return Err("malformed picture".into());
    }
    Ok(())
}

fn is_safe_relative(p: &str) -> bool {
    if p.is_empty() || p.len() > MAX_CLIP_PATH_BYTES || p.starts_with('/') {
        return false;
    }
    p.split('/').all(|c| {
        let reserved = {
            let stem = c.split('.').next().unwrap_or("").to_ascii_uppercase();
            matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.len() == 4
                    && stem.as_bytes()[3].is_ascii_digit())
        };
        !c.is_empty()
            && c != "."
            && c != ".."
            && !reserved
            && !c.ends_with('.')
            && !c.ends_with(' ')
            && !c.chars().any(|ch| {
                ch.is_control() || matches!(ch, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            })
    })
}

/// State of one transfer being received.
struct Incoming {
    id: u64,
    key: String,
    offer: ClipOffer,
    dir: PathBuf,
    /// Index into `offer.entries` of the file being written.
    entry: usize,
    left: u64,
    file: Option<tokio::fs::File>,
    done: u64,
}

impl Incoming {
    fn new(offer: ClipOffer, dir: PathBuf, key: String) -> Self {
        Self {
            id: offer.id,
            key,
            offer,
            dir,
            entry: 0,
            left: 0,
            file: None,
            done: 0,
        }
    }

    /// Create folders and open files up to the next file that still needs bytes.
    async fn advance(&mut self) -> Result<(), String> {
        while self.left == 0 {
            if let Some(mut f) = self.file.take() {
                f.flush().await.map_err(|e| e.to_string())?;
                self.entry += 1;
            }
            let Some(e) = self.offer.entries.get(self.entry) else {
                return Ok(());
            };
            let path = self
                .dir
                .join(e.path.replace('/', std::path::MAIN_SEPARATOR_STR));
            if e.dir {
                tokio::fs::create_dir_all(&path)
                    .await
                    .map_err(|e| e.to_string())?;
                self.entry += 1;
                continue;
            }
            let f = tokio::fs::File::create(&path)
                .await
                .map_err(|err| format!("Can't save {}: {err}", e.path))?;
            if e.size == 0 {
                self.entry += 1;
                drop(f);
                continue;
            }
            self.file = Some(f);
            self.left = e.size;
        }
        Ok(())
    }

    async fn write(&mut self, mut data: &[u8]) -> Result<(), String> {
        while !data.is_empty() {
            self.advance().await?;
            let Some(f) = self.file.as_mut() else {
                return Err("more data than announced".into());
            };
            let n = (self.left as usize).min(data.len());
            f.write_all(&data[..n])
                .await
                .map_err(|e| format!("Can't save: {e}"))?;
            self.left -= n as u64;
            self.done += n as u64;
            data = &data[n..];
        }
        Ok(())
    }

    async fn finish(&mut self) -> Result<(), String> {
        self.advance().await?;
        if let Some(mut f) = self.file.take() {
            f.flush().await.map_err(|e| e.to_string())?;
        }
        if self.done != self.offer.total {
            return Err("transfer ended early".into());
        }
        Ok(())
    }
}

pub fn fmt_size(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.1} GB", n as f64 / (1u64 << 30) as f64)
    } else if n >= 1 << 20 {
        format!("{:.1} MB", n as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", n.div_ceil(1024))
    }
}

/// Receiving side of files fetched on paste: the platform reads an entry, we ask the peer.
struct LazySource {
    transfers: Arc<Transfers>,
    peer_id: [u8; 16],
    id: u64,
    tx: mpsc::Sender<LinkCmd>,
}

impl VirtualSource for LazySource {
    fn open(&self, index: usize) -> Box<dyn std::io::Read + Send> {
        Box::new(LazyReader {
            transfers: self.transfers.clone(),
            peer_id: self.peer_id,
            id: self.id,
            index: index as u32,
            tx: self.tx.clone(),
            rx: None,
            buf: Vec::new(),
            pos: 0,
            done: false,
        })
    }
}

/// Blocking reader over one fetched entry. The fetch starts on the first read, so entries an
/// app never reads are never sent.
struct LazyReader {
    transfers: Arc<Transfers>,
    peer_id: [u8; 16],
    id: u64,
    index: u32,
    tx: mpsc::Sender<LinkCmd>,
    rx: Option<mpsc::Receiver<Result<Vec<u8>, String>>>,
    buf: Vec<u8>,
    pos: usize,
    done: bool,
}

impl std::io::Read for LazyReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            if self.pos < self.buf.len() {
                let n = (self.buf.len() - self.pos).min(out.len());
                out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
                self.pos += n;
                return Ok(n);
            }
            if self.done {
                return Ok(0);
            }
            if self.rx.is_none() {
                let (ptx, prx) = mpsc::channel(32);
                self.transfers
                    .parts
                    .lock()
                    .insert((self.peer_id, self.id, self.index), ptx);
                self.tx
                    .blocking_send(LinkCmd::Fetch {
                        id: self.id,
                        index: self.index,
                    })
                    .map_err(|_| std::io::Error::other("the other PC is not connected"))?;
                self.rx = Some(prx);
            }
            match self.rx.as_mut().and_then(|r| r.blocking_recv()) {
                Some(Ok(data)) => {
                    self.buf = data;
                    self.pos = 0;
                }
                Some(Err(e)) => return Err(std::io::Error::other(e)),
                None => self.done = true,
            }
        }
    }
}

impl Drop for LazyReader {
    fn drop(&mut self) {
        // Stopped early (paste cancelled): forget the fetch; late data is ignored.
        if !self.done {
            self.transfers
                .parts
                .lock()
                .remove(&(self.peer_id, self.id, self.index));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(kind: ClipKind, entries: Vec<(&str, u64, bool)>) -> ClipOffer {
        let entries: Vec<ClipEntry> = entries
            .into_iter()
            .map(|(p, s, d)| ClipEntry {
                path: p.into(),
                size: s,
                dir: d,
            })
            .collect();
        ClipOffer {
            id: 1,
            kind,
            total: entries.iter().filter(|e| !e.dir).map(|e| e.size).sum(),
            text: String::new(),
            entries,
        }
    }

    #[test]
    fn versions() {
        assert!(peer_supports_transfer("0.3.0"));
        assert!(peer_supports_transfer("1.0.0"));
        assert!(peer_supports_transfer("0.3.1-beta"));
        assert!(!peer_supports_transfer("0.2.9"));
        assert!(!peer_supports_transfer(""));
    }

    #[test]
    fn rejects_unsafe_paths() {
        for bad in [
            "../evil.txt",
            "a/../../b",
            "/abs",
            "C:/Windows/x",
            "a\\b",
            "CON",
            "nul.txt",
            "COM1",
            "lpt9.log",
            "trailing.",
            "trailing ",
            "a//b",
            "ok/./x",
            "bell\u{7}",
            "what?",
            "con.d/x",
        ] {
            assert!(!is_safe_relative(bad), "{bad}");
        }
        for good in [
            "report.pdf",
            "Photos/2026/IMG 0001.JPG",
            "ünïcødé/文件.txt",
            "COMMAND.txt",
            "icon/x",
            "console.log",
        ] {
            assert!(is_safe_relative(good), "{good}");
        }
    }

    #[test]
    fn offer_structure_is_checked() {
        let ok = offer(
            ClipKind::Files,
            vec![
                ("dir", 0, true),
                ("dir/a.txt", 3, false),
                ("b.bin", 2, false),
            ],
        );
        assert!(validate_entries(&ok).is_ok());
        let orphan = offer(ClipKind::Files, vec![("dir/a.txt", 3, false)]);
        assert!(validate_entries(&orphan).is_err());
        let mut bad_total = ok.clone();
        bad_total.total += 1;
        assert!(validate_entries(&bad_total).is_err());
        let dup = offer(
            ClipKind::Files,
            vec![("A.txt", 1, false), ("a.txt", 1, false)],
        );
        assert!(validate_entries(&dup).is_err());
        let img = offer(ClipKind::Image, vec![("other.png", 3, false)]);
        assert!(validate_entries(&img).is_err());
    }
}
