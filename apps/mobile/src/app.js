// FlowKVM Remote. The connection itself lives in Rust (see src-tauri/src/lib.rs); this page
// keeps the list of PCs, draws the remote and turns touches into the PC remote's messages.
const tauri = window.__TAURI__;
const invoke = tauri ? tauri.core.invoke : async () => {};
const listen = tauri ? tauri.event.listen : async () => {};
const $ = (id) => document.getElementById(id);
const icon = (name) => `<svg><use href="#i-${name}"/></svg>`;

/* ───────────── Preferences (kept on the phone) ───────────── */

const prefs = Object.assign(
  { speed: 2.2, scroll: 4, natural: false, haptics: true },
  (() => {
    try {
      return JSON.parse(localStorage.getItem("prefs") || "{}");
    } catch {
      return {};
    }
  })(),
);
const savePrefs = () => localStorage.setItem("prefs", JSON.stringify(prefs));
const buzz = () => prefs.haptics && navigator.vibrate && navigator.vibrate(8);

/* ───────────── This phone ───────────── */

// Its id: made once; the PC remembers it once accepted there.
let phoneId = localStorage.getItem("id");
if (!phoneId || !/^[0-9a-f]{32}$/.test(phoneId)) {
  const b = new Uint8Array(16);
  crypto.getRandomValues(b);
  phoneId = Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
  localStorage.setItem("id", phoneId);
}
const phoneName = /iPhone|iPad/.test(navigator.userAgent) ? "iPhone" : /Android/.test(navigator.userAgent) ? "Android phone" : "Phone";

/* ───────────── Your PCs ───────────── */

const load = () => {
  try {
    return JSON.parse(localStorage.getItem("pcs") || "[]");
  } catch {
    return [];
  }
};
const save = (pcs) => localStorage.setItem("pcs", JSON.stringify(pcs));

function drawList() {
  const box = $("saved");
  box.innerHTML = "";
  const pcs = load();
  $("empty").hidden = pcs.length > 0;
  for (const [i, pc] of pcs.entries()) {
    const row = document.createElement("div");
    row.className = "card pc";
    row.setAttribute("role", "button");
    row.tabIndex = 0;
    row.innerHTML = `<span class="ic">${icon("monitor")}</span>
      <span class="meta"><b></b><small></small></span>
      <button class="del" aria-label="Remove">${icon("trash")}</button>
      <span class="go">${icon("chevron")}</span>`;
    row.querySelector("b").textContent = pc.name || "PC";
    row.querySelector("small").textContent = pc.addr;
    row.onclick = () => openRemote(pc);
    row.querySelector(".del").onclick = (e) => {
      e.stopPropagation();
      if (!confirm(`Remove ${pc.name || pc.addr}?`)) return;
      const list = load();
      list.splice(i, 1);
      save(list);
      drawList();
    };
    box.append(row);
  }
}

$("add").onsubmit = async (e) => {
  e.preventDefault();
  const pc = { name: $("name").value.trim(), addr: $("addr").value.trim() };
  if (!pc.addr) return ($("adderr").textContent = "Enter the address shown on the PC.");
  $("adderr").textContent = "";
  const pcs = load().filter((p) => p.addr !== pc.addr);
  pcs.push(pc);
  save(pcs);
  $("add").reset();
  drawList();
  openRemote(pc);
};

/* ───────────── The remote ───────────── */

let current = null;
const send = (m) => invoke("send", { msg: m }).catch(() => {});

async function openRemote(pc) {
  current = pc;
  $("list").hidden = true;
  $("remote").hidden = false;
  $("title").textContent = pc.name || pc.addr;
  setState(false, "Connecting…");
  $("pcs").innerHTML = "";
  try {
    await invoke("connect", { addr: pc.addr, id: phoneId, name: phoneName });
  } catch (e) {
    back();
    $("adderr").textContent = String(e);
  }
}

function back() {
  invoke("disconnect").catch(() => {});
  current = null;
  $("keys").hidden = true;
  $("keysbtn").classList.remove("on");
  $("remote").hidden = true;
  $("list").hidden = false;
}
$("back").onclick = back;

function setState(on, text) {
  $("state").classList.toggle("off", !on);
  $("statetext").textContent = text;
}

listen("remote-state", ({ payload }) => {
  if (payload.state === "connected") setState(true, "Connected");
  else if (payload.state === "connecting") setState(false, "Connecting…");
  else if (payload.state === "waiting") setState(false, "Accept this phone on the PC");
  else setState(false, payload.detail || "Disconnected");
});

listen("remote-status", ({ payload: s }) => {
  const box = $("pcs");
  box.innerHTML = "";
  if (s.pointer_on) setState(true, `Pointer on ${s.pointer_on}`);
  if (!s.pcs || s.pcs.length < 2) return;
  for (const p of s.pcs) {
    const b = document.createElement("button");
    b.className = "chip" + (p.name === s.pointer_on ? " on" : "");
    b.innerHTML = icon("monitor") + "<span></span>";
    b.querySelector("span").textContent = p.name;
    b.onclick = () => (buzz(), send({ t: "sw", id: p.id }));
    box.append(b);
  }
});

/* Touchpad: one finger moves, a tap clicks (two fingers: right click), two fingers scroll;
   the strip on the right edge scrolls with one finger. */
const pad = $("pad");
let last = null,
  touchStart = 0,
  moved = 0,
  fingers = 0,
  onStrip = false,
  acc = { x: 0, y: 0 },
  pending = null;
const flush = () => {
  pending = null;
  const x = Math.trunc(acc.x),
    y = Math.trunc(acc.y);
  if (x || y) {
    acc.x -= x;
    acc.y -= y;
    send({ t: "m", x, y });
  }
};
const scroll = (dx, dy) => {
  const k = prefs.scroll * (prefs.natural ? 1 : -1);
  send({ t: "w", y: Math.round(dy * k), x: Math.round(-dx * k) });
};
const ripple = (x, y) => {
  const r = document.createElement("span");
  const box = pad.getBoundingClientRect();
  r.className = "ripple";
  r.style.left = `${x - box.left}px`;
  r.style.top = `${y - box.top}px`;
  pad.append(r);
  setTimeout(() => r.remove(), 400);
};
pad.addEventListener("touchstart", (e) => {
  e.preventDefault();
  pad.classList.add("touching");
  fingers = Math.max(fingers, e.touches.length);
  const t = e.touches[0];
  last = { x: t.clientX, y: t.clientY };
  if (e.touches.length === 1) {
    touchStart = Date.now();
    moved = 0;
    fingers = 1;
    const box = pad.getBoundingClientRect();
    onStrip = t.clientX > box.right - 36;
  }
});
pad.addEventListener("touchmove", (e) => {
  e.preventDefault();
  const t = e.touches[0];
  const dx = t.clientX - last.x,
    dy = t.clientY - last.y;
  last = { x: t.clientX, y: t.clientY };
  moved += Math.abs(dx) + Math.abs(dy);
  if (e.touches.length >= 2 || onStrip) return scroll(dx, dy);
  const v = Math.min(3, 1 + Math.hypot(dx, dy) / 12); // faster swipes go further
  acc.x += dx * prefs.speed * v;
  acc.y += dy * prefs.speed * v;
  if (!pending) pending = requestAnimationFrame(flush);
});
pad.addEventListener("touchend", (e) => {
  e.preventDefault();
  if (e.touches.length) return;
  pad.classList.remove("touching");
  if (Date.now() - touchStart < 250 && moved < 10 && !onStrip) {
    const b = fingers >= 2 ? 2 : 1;
    send({ t: "b", b, d: true });
    send({ t: "b", b, d: false });
    ripple(last.x, last.y);
    buzz();
  }
  fingers = 0;
});

/* Click buttons: held for dragging. */
const hold = (id, b) => {
  const el = $(id);
  el.addEventListener("touchstart", (e) => {
    e.preventDefault();
    el.classList.add("held");
    buzz();
    send({ t: "b", b, d: true });
  });
  el.addEventListener("touchend", (e) => {
    e.preventDefault();
    el.classList.remove("held");
    send({ t: "b", b, d: false });
  });
};
hold("left", 1);
hold("right", 2);

/* Keys and shortcuts. */
document.querySelectorAll("[data-k]").forEach((el) => (el.onclick = () => (buzz(), send({ t: "s", k: el.dataset.k }))));
document.querySelectorAll("[data-x]").forEach((el) => (el.onclick = () => (buzz(), send({ t: "x", c: el.dataset.x }))));
$("keysbtn").onclick = () => {
  const show = $("keys").hidden;
  $("keys").hidden = !show;
  $("keysbtn").classList.toggle("on", show);
};

/* Typing: characters go as keys; the hidden field stays empty. */
const kb = $("kb");
$("kbtn").onclick = () => kb.focus();
kb.addEventListener("focus", () => $("kbtn").classList.add("on"));
kb.addEventListener("blur", () => $("kbtn").classList.remove("on"));
kb.addEventListener("input", () => {
  if (kb.value) send({ t: "k", c: kb.value });
  kb.value = "";
});
kb.addEventListener("keydown", (e) => {
  if (["Backspace", "Enter", "Tab"].includes(e.key)) {
    e.preventDefault();
    send({ t: "s", k: e.key });
  }
});

/* Remote settings. */
const sheet = $("sheet");
$("settingsbtn").onclick = () => {
  $("speed").value = prefs.speed;
  $("sspeed").value = prefs.scroll;
  $("natural").checked = prefs.natural;
  $("haptics").checked = prefs.haptics;
  sheet.hidden = false;
};
const closeSheet = () => {
  prefs.speed = Number($("speed").value);
  prefs.scroll = Number($("sspeed").value);
  prefs.natural = $("natural").checked;
  prefs.haptics = $("haptics").checked;
  savePrefs();
  sheet.hidden = true;
};
$("sheetclose").onclick = closeSheet;
sheet.onclick = (e) => e.target === sheet && closeSheet();

drawList();
