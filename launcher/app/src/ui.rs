//! Self-contained HTML5 + CSS3 + JS + SVG + Canvas UI for `kaixabank-launcher.exe`.

pub const LAUNCHER_HTML: &str = r####"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>kaixabank</title>
<style>
  :root {
    --bg-deep: #090414;
    --glass: rgba(20, 10, 40, 0.62);
    --glass-strong: rgba(16, 7, 33, 0.84);
    --border: rgba(255, 111, 181, 0.24);
    --border-bright: rgba(255, 79, 163, 0.72);
    --pink: #ff3d9a;
    --orange: #ff7e36;
    --amber: #ffb84d;
    --cyan: #00e5ff;
    --green: #38f2a4;
    --text: #f7f1ff;
    --muted: #b9a7d6;
    --dim: #7f6ea1;
  }
  * { box-sizing: border-box; user-select: none; -webkit-user-select: none; }
  html, body {
    margin: 0; padding: 0; width: 100%; height: 100%; overflow: hidden;
    background: var(--bg-deep); color: var(--text);
    font-family: "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif;
  }
  #bg-canvas {
    position: fixed; inset: 0; width: 100%; height: 100%; z-index: 0; pointer-events: none;
  }
  .vignette {
    position: fixed; inset: 0; z-index: 1; pointer-events: none;
    background: radial-gradient(circle at 75% 22%, rgba(255, 79, 163, 0.14), transparent 52%),
                linear-gradient(180deg, rgba(9, 4, 20, 0.45) 0%, rgba(9, 4, 20, 0.25) 45%, rgba(8, 3, 18, 0.86) 100%);
    border: 1px solid rgba(255, 111, 181, 0.28);
  }

  /* Splash overlay */
  #splash {
    position: fixed; inset: 0; z-index: 99;
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 16px;
    background: radial-gradient(circle at 50% 42%, #240b3f 0%, #090414 75%);
    transition: opacity 0.45s cubic-bezier(0.22, 1, 0.36, 1), visibility 0.45s;
  }
  #splash.done { opacity: 0; visibility: hidden; pointer-events: none; }
  .splash-bar {
    width: 190px; height: 3px; border-radius: 99px; background: rgba(255,255,255,0.09); overflow: hidden;
  }
  .splash-bar > span {
    display: block; height: 100%; width: 45%;
    background: linear-gradient(90deg, var(--cyan), var(--pink), var(--amber));
    animation: splashSlide 0.65s ease-out forwards;
  }
  @keyframes splashSlide { from { width: 10%; } to { width: 100%; } }

  /* App shell */
  .shell {
    position: relative; z-index: 2; height: 100%;
    display: grid; grid-template-rows: 58px 1fr 48px;
    padding: 0 24px 14px 24px;
  }

  /* Frameless Titlebar */
  .titlebar {
    display: flex; align-items: center; justify-content: space-between;
    padding-top: 8px; cursor: grab;
  }
  .titlebar:active { cursor: grabbing; }
  .brand { display: flex; align-items: center; gap: 12px; pointer-events: none; }
  .brand-title { font-size: 20px; font-weight: 800; letter-spacing: 0.4px; }
  .brand-sub {
    font-size: 10px; font-weight: 700; letter-spacing: 1.5px; text-transform: uppercase;
    padding: 3px 8px; border-radius: 6px;
    background: rgba(255, 61, 154, 0.18); border: 1px solid rgba(255, 126, 54, 0.45);
    color: #ffd3e8;
  }
  .title-actions { display: flex; align-items: center; gap: 8px; }
  .ver-pill {
    display: inline-flex; align-items: center; gap: 7px;
    padding: 5px 11px; border-radius: 99px; font-size: 11.5px; font-weight: 600;
    background: rgba(18, 9, 36, 0.72); border: 1px solid rgba(0, 229, 255, 0.30);
    color: #cbf7ff; cursor: pointer; transition: 0.2s ease; backdrop-filter: blur(10px);
  }
  .ver-pill:hover { border-color: var(--cyan); box-shadow: 0 0 14px rgba(0, 229, 255, 0.25); }
  .ver-pill.update-ready {
    border-color: rgba(255, 184, 77, 0.85); background: rgba(65, 36, 12, 0.78); color: #ffe3b0;
  }
  .win-btn {
    width: 34px; height: 30px; border-radius: 8px; border: 1px solid rgba(255,255,255,0.12);
    background: rgba(24, 12, 46, 0.68); color: var(--text); font-size: 14px;
    display: grid; place-items: center; cursor: pointer; transition: 0.18s ease;
  }
  .win-btn:hover { background: rgba(255, 61, 154, 0.28); border-color: var(--pink); }
  .win-btn.close:hover { background: rgba(235, 52, 88, 0.82); border-color: #ff6c87; }

  /* Main content */
  .main {
    display: grid; grid-template-columns: 1.18fr 0.92fr; gap: 20px; align-items: stretch;
    padding: 12px 0 8px 0; min-height: 0;
  }
  .panel {
    background: var(--glass); border: 1px solid var(--border); border-radius: 18px;
    padding: 18px 20px; backdrop-filter: blur(16px);
    box-shadow: 0 16px 40px rgba(4, 1, 12, 0.55);
    display: flex; flex-direction: column; min-height: 0;
  }
  .section-label {
    font-size: 10.5px; font-weight: 700; letter-spacing: 1.5px; text-transform: uppercase;
    color: #ff9ce0; margin-bottom: 11px;
  }

  /* Profile cards */
  .profiles { display: flex; flex-direction: column; gap: 12px; }
  .card {
    position: relative; border-radius: 14px; padding: 14px 16px;
    background: rgba(14, 7, 29, 0.72); border: 1.5px solid rgba(255, 111, 181, 0.18);
    cursor: pointer; transition: transform 0.22s ease, border-color 0.22s ease, box-shadow 0.22s ease, background 0.22s ease;
  }
  .card:hover {
    transform: translateY(-2px);
    border-color: rgba(255, 145, 92, 0.62);
    background: rgba(26, 11, 51, 0.80);
  }
  .card.active {
    border-color: var(--pink);
    background: linear-gradient(135deg, rgba(46, 13, 74, 0.88), rgba(24, 9, 44, 0.90));
    box-shadow: 0 0 26px rgba(255, 61, 154, 0.24), inset 0 0 18px rgba(255, 126, 54, 0.08);
  }
  .card-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .card-name { font-size: 16px; font-weight: 700; color: #fff; }
  .card-tag {
    font-size: 9.5px; font-weight: 800; letter-spacing: 1px; text-transform: uppercase;
    padding: 3px 8px; border-radius: 6px;
  }
  .tag-rec { background: rgba(0, 229, 255, 0.16); color: #8ff6ff; border: 1px solid rgba(0, 229, 255, 0.35); }
  .tag-ref { background: rgba(255, 158, 94, 0.16); color: #ffd4b3; border: 1px solid rgba(255, 158, 94, 0.35); }
  .card-desc { font-size: 12px; color: var(--muted); margin: 6px 0 10px 0; line-height: 1.4; }
  .badges { display: flex; flex-wrap: wrap; gap: 6px; }
  .badge {
    font-size: 10.5px; font-weight: 600; padding: 3px 8px; border-radius: 6px;
    background: rgba(255, 255, 255, 0.06); border: 1px solid rgba(255, 255, 255, 0.10);
    color: #e9dcff; font-family: "Cascadia Code", "Consolas", monospace;
  }
  .card.active .badge { border-color: rgba(255, 61, 154, 0.32); }

  /* Executable selector */
  .exe-box { margin-top: auto; padding-top: 14px; }
  .exe-row { display: grid; grid-template-columns: 1fr auto; gap: 10px; }
  .exe-input {
    height: 36px; border-radius: 10px; padding: 0 12px;
    background: rgba(9, 4, 21, 0.85); border: 1px solid rgba(255, 111, 181, 0.28);
    color: #efe7ff; font-size: 12px; font-family: "Cascadia Code", "Consolas", monospace;
    display: flex; align-items: center; overflow: hidden; white-space: nowrap; text-overflow: ellipsis;
  }
  .btn-glass {
    height: 36px; padding: 0 14px; border-radius: 10px;
    background: rgba(34, 15, 62, 0.72); border: 1px solid rgba(255, 111, 181, 0.34);
    color: var(--text); font-size: 12px; font-weight: 600; cursor: pointer;
    display: inline-flex; align-items: center; justify-content: center; gap: 6px;
    transition: 0.18s ease;
  }
  .btn-glass:hover {
    background: rgba(65, 23, 108, 0.88); border-color: var(--orange);
    box-shadow: 0 0 14px rgba(255, 126, 54, 0.24);
  }
  .btn-glass:disabled { opacity: 0.45; cursor: not-allowed; }

  /* Environment status panel */
  .status-list { display: flex; flex-direction: column; gap: 8px; }
  .status-item {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 9px 12px; border-radius: 11px;
    background: rgba(12, 6, 26, 0.66); border: 1px solid rgba(255, 255, 255, 0.08);
  }
  .status-left { display: flex; align-items: center; gap: 9px; font-size: 12.5px; font-weight: 600; }
  .dot {
    width: 9px; height: 9px; border-radius: 50%; flex-shrink: 0;
  }
  .dot.ok { background: var(--green); box-shadow: 0 0 10px rgba(56, 242, 164, 0.75); }
  .dot.warn { background: var(--amber); box-shadow: 0 0 10px rgba(255, 184, 77, 0.75); }
  .status-val { font-size: 11.5px; color: var(--muted); text-align: right; }

  .hw-box {
    margin-top: 10px; padding: 9px 12px; border-radius: 11px;
    background: rgba(10, 5, 22, 0.56); border: 1px solid rgba(0, 229, 255, 0.16);
    font-size: 11px; color: #bdefff; line-height: 1.45;
  }

  .util-grid {
    display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; margin-top: 12px;
  }

  /* Primary PLAY CTA */
  .play-wrap { margin-top: auto; padding-top: 14px; display: flex; flex-direction: column; gap: 8px; }
  .btn-play {
    position: relative; width: 100%; height: 54px; border: none; border-radius: 14px;
    background: linear-gradient(120deg, #ff2e8d 0%, #ff7a33 55%, #ffb84d 100%);
    color: #fff; font-size: 15.5px; font-weight: 800; letter-spacing: 0.9px; text-transform: uppercase;
    cursor: pointer; transition: transform 0.18s ease, box-shadow 0.22s ease, filter 0.22s ease;
    box-shadow: 0 8px 28px rgba(255, 46, 141, 0.44);
    display: flex; align-items: center; justify-content: center; gap: 10px;
  }
  .btn-play:hover { transform: translateY(-1px); box-shadow: 0 12px 34px rgba(255, 80, 120, 0.62); filter: brightness(1.06); }
  .btn-play:active { transform: translateY(1px); }
  .btn-play.running {
    background: linear-gradient(120deg, #007ea8 0%, #00c4d6 50%, #38f2a4 100%);
    box-shadow: 0 8px 28px rgba(0, 229, 255, 0.42);
    animation: pulseRun 1.8s ease-in-out infinite;
  }
  @keyframes pulseRun {
    0%, 100% { box-shadow: 0 6px 24px rgba(0, 229, 255, 0.36); }
    50% { box-shadow: 0 8px 34px rgba(56, 242, 164, 0.62); }
  }
  .run-row { display: flex; gap: 8px; }
  .btn-stop {
    height: 54px; padding: 0 16px; border-radius: 14px; border: 1px solid rgba(255, 92, 124, 0.55);
    background: rgba(120, 18, 44, 0.68); color: #ffd9e1; font-size: 12px; font-weight: 700;
    cursor: pointer; transition: 0.18s ease; display: none;
  }
  .btn-stop.visible { display: inline-flex; align-items: center; justify-content: center; }
  .btn-stop:hover { background: rgba(185, 28, 66, 0.88); }

  .error-banner {
    font-size: 11.5px; color: #ffd4dc; background: rgba(170, 24, 58, 0.42);
    border: 1px solid rgba(255, 92, 124, 0.48); border-radius: 9px; padding: 7px 10px;
    display: none;
  }
  .error-banner.visible { display: block; }

  /* Footer */
  .footer {
    display: flex; align-items: center; justify-content: space-between;
    font-size: 11.5px; color: var(--muted); padding-top: 4px;
  }
  .footer-links { display: flex; align-items: center; gap: 14px; }
  .link-btn {
    background: none; border: none; padding: 0; color: #9cecff; font-size: 11.5px; font-weight: 600;
    cursor: pointer; text-decoration: none; transition: color 0.15s;
  }
  .link-btn:hover { color: #fff; text-decoration: underline; }

  /* Animated Changelog Modal */
  .modal-backdrop {
    position: fixed; inset: 0; z-index: 40;
    background: rgba(6, 2, 14, 0.72); backdrop-filter: blur(8px);
    display: flex; align-items: center; justify-content: center;
    opacity: 0; visibility: hidden; transition: opacity 0.24s ease, visibility 0.24s ease;
  }
  .modal-backdrop.open { opacity: 1; visibility: visible; }
  .modal {
    width: 780px; max-width: 90vw; height: 490px; max-height: 84vh;
    background: var(--glass-strong); border: 1px solid var(--border-bright); border-radius: 18px;
    display: flex; flex-direction: column; overflow: hidden;
    transform: translateY(14px) scale(0.97); transition: transform 0.24s cubic-bezier(0.22, 1, 0.36, 1);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.72);
  }
  .modal-backdrop.open .modal { transform: translateY(0) scale(1); }
  .modal-head {
    display: flex; align-items: center; justify-content: space-between;
    padding: 14px 20px; border-bottom: 1px solid rgba(255, 111, 181, 0.22);
  }
  .modal-title { font-size: 15px; font-weight: 700; color: #fff; }
  .modal-body {
    padding: 16px 22px; overflow-y: auto; font-size: 12.5px; line-height: 1.55; color: #dfd4f2;
    user-select: text; -webkit-user-select: text;
  }
  .modal-body h2 { color: #ff9ce0; font-size: 14.5px; margin: 16px 0 6px 0; border-bottom: 1px solid rgba(255,255,255,0.08); padding-bottom: 4px; }
  .modal-body h3 { color: #8ff6ff; font-size: 13px; margin: 12px 0 4px 0; }
  .modal-body ul { margin: 4px 0 10px 0; padding-left: 18px; }
  .modal-body li { margin-bottom: 4px; }
  .modal-body code {
    font-family: "Cascadia Code", "Consolas", monospace; font-size: 11.5px;
    background: rgba(255,255,255,0.08); padding: 1px 5px; border-radius: 4px; color: #ffd79e;
  }
  ::-webkit-scrollbar { width: 7px; }
  ::-webkit-scrollbar-track { background: transparent; }
  ::-webkit-scrollbar-thumb { background: rgba(255, 61, 154, 0.38); border-radius: 99px; }
</style>
</head>
<body>
<canvas id="bg-canvas"></canvas>
<div class="vignette"></div>

<!-- Splash Screen -->
<div id="splash">
  <svg width="64" height="64" viewBox="0 0 64 64" fill="none">
    <defs>
      <linearGradient id="spGrad" x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#00e5ff"/>
        <stop offset="50%" stop-color="#ff3d9a"/>
        <stop offset="100%" stop-color="#ffb84d"/>
      </linearGradient>
    </defs>
    <rect x="4" y="4" width="56" height="56" rx="16" fill="#140728" stroke="url(#spGrad)" stroke-width="2.5"/>
    <path d="M21 18V46M21 33L39 18M27 28L43 46" stroke="url(#spGrad)" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/>
  </svg>
  <div style="font-size:20px;font-weight:800;letter-spacing:1.2px;">kaixabank</div>
  <div class="splash-bar"><span></span></div>
</div>

<div class="shell">
  <!-- Custom Frameless Titlebar -->
  <header class="titlebar" id="titlebar">
    <div class="brand">
      <svg width="30" height="30" viewBox="0 0 64 64" fill="none">
        <defs>
          <linearGradient id="logoGrad" x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#00e5ff"/>
            <stop offset="52%" stop-color="#ff3d9a"/>
            <stop offset="100%" stop-color="#ffb84d"/>
          </linearGradient>
        </defs>
        <rect x="4" y="4" width="56" height="56" rx="16" fill="#180930" stroke="url(#logoGrad)" stroke-width="3"/>
        <path d="M21 18V46M21 33L39 18M27 28L43 46" stroke="url(#logoGrad)" stroke-width="4.8" stroke-linecap="round" stroke-linejoin="round"/>
      </svg>
      <span class="brand-title">kaixabank</span>
      <span class="brand-sub">D3D12 Runtime</span>
    </div>
    <div class="title-actions">
      <button class="ver-pill" id="btn-version" title="Check GitHub Releases">
        <span id="ver-text">v1.3</span>
      </button>
      <button class="win-btn" id="btn-min" title="Minimize">&#8211;</button>
      <button class="win-btn close" id="btn-close" title="Close">&#10005;</button>
    </div>
  </header>

  <!-- Main Workspace -->
  <main class="main">
    <!-- Left Column: Profiles & Executable -->
    <section class="panel">
      <div class="section-label">Launch Profiles (presets/)</div>
      <div class="profiles">
        <div class="card active" id="card-sx" data-profile="series_x">
          <div class="card-head">
            <span class="card-name">Xbox Series X</span>
            <span class="card-pill">Primary Default</span>
          </div>
          <div class="card-desc">
            Primary Series X profile: 1920x1080 render + 4K UI, FSR Quality (0.67) + FG, RCAS 0.50, and Ray Tracing ON.
          </div>
          <div class="badges">
            <span class="badge">series-x</span>
            <span class="badge">1920x1080</span>
            <span class="badge">FSR 0.67 + FG</span>
            <span class="badge">RCAS 0.50</span>
            <span class="badge">4K UI</span>
            <span class="badge">RT ON</span>
          </div>
        </div>

        <div class="card" id="card-ss" data-profile="series_s">
          <div class="card-head">
            <span class="card-name">Xbox Series S</span>
            <span class="card-tag tag-ref">Secondary</span>
          </div>
          <div class="card-desc">
            Secondary Series S profile: 1920x1080 render + 4K UI, FSR Quality (0.67) + FG, RCAS 0.50, and Ray Tracing ON.
          </div>
          <div class="badges">
            <span class="badge">series-s</span>
            <span class="badge">1920x1080</span>
            <span class="badge">FSR 0.67 + FG</span>
            <span class="badge">RCAS 0.50</span>
            <span class="badge">4K UI</span>
            <span class="badge">RT ON</span>
          </div>
        </div>
      </div>

      <div class="exe-box">
        <div class="section-label" style="margin-bottom:8px;">Game Executable (config.bat)</div>
        <div class="exe-row">
          <div class="exe-input" id="exe-path" title="">Not configured — click Browse...</div>
          <button class="btn-glass" id="btn-browse">Browse...</button>
        </div>
      </div>
    </section>

    <!-- Right Column: Environment Health, Utilities & PLAY -->
    <section class="panel">
      <div class="section-label">Environment Status</div>
      <div class="status-list">
        <div class="status-item">
          <div class="status-left"><span class="dot warn" id="dot-exe"></span><span>kaixabank.exe</span></div>
          <div class="status-val" id="val-exe">Checking...</div>
        </div>
        <div class="status-item">
          <div class="status-left"><span class="dot warn" id="dot-cache"></span><span>Shader Cache</span></div>
          <div class="status-val" id="val-cache">Checking...</div>
        </div>
        <div class="status-item">
          <div class="status-left"><span class="dot warn" id="dot-game"></span><span>Title Executable</span></div>
          <div class="status-val" id="val-game">Checking...</div>
        </div>
        <div class="status-item">
          <div class="status-left"><span class="dot warn" id="dot-presets"></span><span>Backend Presets</span></div>
          <div class="status-val" id="val-presets">Checking...</div>
        </div>
      </div>

      <div class="hw-box" id="hw-info">Detecting hardware...</div>

      <div class="util-grid">
        <button class="btn-glass" id="btn-logs">Open Logs</button>
        <button class="btn-glass" id="btn-changelog">Changelog</button>
        <button class="btn-glass" id="btn-github">GitHub</button>
      </div>

      <div class="play-wrap">
        <div class="error-banner" id="error-banner"></div>
        <div class="run-row">
          <button class="btn-play" id="btn-play">
            <span id="play-label">PLAY - Xbox Series X</span>
          </button>
          <button class="btn-stop" id="btn-stop" title="Signal clean shutdown">Stop</button>
        </div>
      </div>
    </section>
  </main>

  <!-- Footer -->
  <footer class="footer">
    <span id="footer-status">Ready · F2 Free Cursor · F9 Perf Panel · F10 Settings</span>
    <div class="footer-links">
      <button class="link-btn" id="btn-releases">GitHub Releases</button>
      <button class="link-btn" id="btn-check-upd">Check Updates</button>
    </div>
  </footer>
</div>

<!-- Changelog Modal -->
<div class="modal-backdrop" id="modal-bg">
  <div class="modal">
    <div class="modal-head">
      <span class="modal-title" id="modal-title">kaixabank — Changelog</span>
      <button class="win-btn close" id="btn-modal-close">&#10005;</button>
    </div>
    <div class="modal-body" id="modal-body"></div>
  </div>
</div>

<script>
(() => {
  const post = (msg) => window.chrome && window.chrome.webview && window.chrome.webview.postMessage(msg);

  // --- Procedural Neon Sunset + Palms + Grid + Particles Canvas ---
  const canvas = document.getElementById("bg-canvas");
  const ctx = canvas.getContext("2d");
  let W = 0, H = 0, gridOffset = 0;
  const particles = Array.from({ length: 34 }, () => ({
    x: Math.random(), y: Math.random(),
    r: 0.9 + Math.random() * 1.9,
    vy: 0.00018 + Math.random() * 0.00045,
    vx: (Math.random() - 0.5) * 0.00025,
    a: 0.25 + Math.random() * 0.55,
    hue: Math.random() > 0.45 ? "#ff4fa3" : "#00e5ff"
  }));

  function resize() {
    const dpr = window.devicePixelRatio || 1;
    W = window.innerWidth; H = window.innerHeight;
    canvas.width = W * dpr; canvas.height = H * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }
  window.addEventListener("resize", resize);
  resize();

  function drawPalm(x, baseY, scale, sway) {
    ctx.save();
    ctx.translate(x, baseY);
    ctx.fillStyle = "rgba(8, 3, 18, 0.86)";
    // Trunk
    ctx.beginPath();
    ctx.moveTo(-4 * scale, 0);
    ctx.quadraticCurveTo(8 * scale + sway * 4, -60 * scale, 16 * scale + sway * 8, -125 * scale);
    ctx.lineTo(21 * scale + sway * 8, -125 * scale);
    ctx.quadraticCurveTo(13 * scale + sway * 4, -58 * scale, 3 * scale, 0);
    ctx.closePath();
    ctx.fill();
    // Fronds
    const topX = 18 * scale + sway * 8;
    const topY = -124 * scale;
    const angles = [-2.55, -2.0, -1.35, -0.55, 0.15, 0.72];
    for (const ang of angles) {
      ctx.save();
      ctx.translate(topX, topY);
      ctx.rotate(ang + sway * 0.05);
      ctx.beginPath();
      ctx.moveTo(0, 0);
      ctx.quadraticCurveTo(28 * scale, -14 * scale, 56 * scale, 10 * scale);
      ctx.quadraticCurveTo(26 * scale, 2 * scale, 0, 3 * scale);
      ctx.closePath();
      ctx.fill();
      ctx.restore();
    }
    ctx.restore();
  }

  function renderBg(ts) {
    const t = ts * 0.001;
    // Sky gradient
    const sky = ctx.createLinearGradient(0, 0, 0, H);
    sky.addColorStop(0, "#080312");
    sky.addColorStop(0.50, "#23083c");
    sky.addColorStop(0.70, "#681554");
    sky.addColorStop(1, "#090414");
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, W, H);

    const horizonY = H * 0.67;

    // Segmented Neon Sunset Sun
    const sunX = W * 0.74, sunY = horizonY - 46, sunR = 104;
    ctx.save();
    ctx.beginPath();
    ctx.arc(sunX, sunY, sunR, 0, Math.PI * 2);
    ctx.clip();
    const sunGrad = ctx.createLinearGradient(0, sunY - sunR, 0, sunY + sunR);
    sunGrad.addColorStop(0, "rgba(255, 222, 107, 0.78)");
    sunGrad.addColorStop(0.55, "rgba(255, 79, 163, 0.75)");
    sunGrad.addColorStop(1, "rgba(130, 22, 118, 0.68)");
    ctx.fillStyle = sunGrad;
    ctx.fillRect(sunX - sunR, sunY - sunR, sunR * 2, sunR * 2);
    // Horizontal sunset scanlines
    ctx.fillStyle = "rgba(35, 8, 60, 0.78)";
    for (let i = 0; i < 6; i++) {
      const sy = sunY + 12 + i * 15;
      ctx.fillRect(sunX - sunR, sy, sunR * 2, 2 + i * 1.1);
    }
    ctx.restore();

    // Distant skyline silhouette
    ctx.fillStyle = "rgba(10, 4, 24, 0.78)";
    const blds = [0,42,46,74,90,130,154,196,230,275,320,360,415,460,515,565,615,670,715,765,825,880,940,1040];
    ctx.beginPath();
    ctx.moveTo(0, horizonY);
    for (let i = 0; i < blds.length; i++) {
      const bx = (blds[i] / 1000) * W;
      const bh = 22 + ((i * 37) % 58);
      ctx.lineTo(bx, horizonY - bh);
      ctx.lineTo(bx + W * 0.038, horizonY - bh);
    }
    ctx.lineTo(W, horizonY);
    ctx.closePath();
    ctx.fill();

    // Swaying coastal palms
    const sway = Math.sin(t * 1.15);
    drawPalm(W * 0.05, horizonY + 8, 0.92, sway);
    drawPalm(W * 0.91, horizonY + 12, 1.05, -sway * 0.85);

    // Scrolling 3D perspective neon grid below horizon
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, horizonY, W, H - horizonY);
    ctx.clip();
    ctx.fillStyle = "rgba(9, 4, 22, 0.84)";
    ctx.fillRect(0, horizonY, W, H - horizonY);

    ctx.strokeStyle = "rgba(255, 61, 154, 0.28)";
    ctx.lineWidth = 1;
    const vanishX = W * 0.5;
    for (let i = -14; i <= 14; i++) {
      ctx.beginPath();
      ctx.moveTo(vanishX + i * 24, horizonY);
      ctx.lineTo(vanishX + i * 165, H);
      ctx.stroke();
    }
    gridOffset = (gridOffset + 0.012) % 1;
    for (let i = 0; i < 12; i++) {
      const p = (i + gridOffset) / 12;
      const y = horizonY + Math.pow(p, 2.2) * (H - horizonY);
      ctx.strokeStyle = `rgba(0, 229, 255, ${0.08 + p * 0.28})`;
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(W, y);
      ctx.stroke();
    }
    ctx.restore();

    // Horizon neon glow line
    const hLine = ctx.createLinearGradient(0, 0, W, 0);
    hLine.addColorStop(0, "rgba(0, 229, 255, 0.7)");
    hLine.addColorStop(0.5, "rgba(255, 61, 154, 0.9)");
    hLine.addColorStop(1, "rgba(255, 184, 77, 0.7)");
    ctx.strokeStyle = hLine;
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(0, horizonY);
    ctx.lineTo(W, horizonY);
    ctx.stroke();

    // Ambient floating particles
    for (const pt of particles) {
      pt.y -= pt.vy; pt.x += pt.vx;
      if (pt.y < 0) { pt.y = 1; pt.x = Math.random(); }
      if (pt.x < 0) pt.x = 1; if (pt.x > 1) pt.x = 0;
      ctx.beginPath();
      ctx.arc(pt.x * W, pt.y * H, pt.r, 0, Math.PI * 2);
      ctx.fillStyle = pt.hue;
      ctx.globalAlpha = pt.a;
      ctx.fill();
    }
    ctx.globalAlpha = 1;
    requestAnimationFrame(renderBg);
  }
  requestAnimationFrame(renderBg);

  // --- UI State & Interactions ---
  let state = null;
  let selectedProfile = "series_x";

  const el = (id) => document.getElementById(id);
  const cardSx = el("card-sx");
  const cardSs = el("card-ss");
  const btnPlay = el("btn-play");
  const playLabel = el("play-label");
  const btnStop = el("btn-stop");
  const modalBg = el("modal-bg");

  // Titlebar dragging & window buttons
  el("titlebar").addEventListener("mousedown", (e) => {
    if (e.button === 0 && !e.target.closest("button")) post("drag");
  });
  el("btn-min").addEventListener("click", () => post("minimize"));
  el("btn-close").addEventListener("click", () => post("close"));

  function selectProfile(prof) {
    selectedProfile = prof;
    cardSx.classList.toggle("active", prof === "series_x");
    cardSs.classList.toggle("active", prof === "series_s");
    updatePlayButton();
    post("select:" + prof);
  }
  cardSx.addEventListener("click", () => selectProfile("series_x"));
  cardSs.addEventListener("click", () => selectProfile("series_s"));

  el("btn-browse").addEventListener("click", () => post("browse"));
  el("btn-logs").addEventListener("click", () => post("logs"));
  el("btn-github").addEventListener("click", () => post("github"));
  el("btn-releases").addEventListener("click", () => post("releases"));
  el("btn-check-upd").addEventListener("click", () => post("check_update"));
  el("btn-version").addEventListener("click", () => {
    if (state && state.updateStatus === "available") post("open_latest");
    else post("check_update");
  });

  btnPlay.addEventListener("click", () => {
    if (state && state.running) return;
    post("play:" + selectedProfile);
  });
  btnStop.addEventListener("click", () => post("stop"));

  // Changelog Modal
  function renderMarkdown(md) {
    const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    const inline = (s) => esc(s)
      .replace(/`([^`]+)`/g, "<code>$1</code>")
      .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
      .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1");
    let html = "", inList = false;
    for (const raw of md.split(/\r?\n/)) {
      const line = raw.trim();
      if (!line || line === "---") {
        if (inList) { html += "</ul>"; inList = false; }
        continue;
      }
      if (line.startsWith("### ")) {
        if (inList) { html += "</ul>"; inList = false; }
        html += `<h3>${inline(line.slice(4))}</h3>`;
      } else if (line.startsWith("## ")) {
        if (inList) { html += "</ul>"; inList = false; }
        html += `<h2>${inline(line.slice(3))}</h2>`;
      } else if (line.startsWith("# ")) {
        continue;
      } else if (line.startsWith("- ")) {
        if (!inList) { html += "<ul>"; inList = true; }
        html += `<li>${inline(line.slice(2))}</li>`;
      } else {
        if (inList) { html += "</ul>"; inList = false; }
        html += `<p>${inline(line)}</p>`;
      }
    }
    if (inList) html += "</ul>";
    return html;
  }

  el("btn-changelog").addEventListener("click", () => {
    if (state && state.changelog) {
      el("modal-body").innerHTML = renderMarkdown(state.changelog);
    }
    modalBg.classList.add("open");
  });
  el("btn-modal-close").addEventListener("click", () => modalBg.classList.remove("open"));
  modalBg.addEventListener("click", (e) => {
    if (e.target === modalBg) modalBg.classList.remove("open");
  });
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") modalBg.classList.remove("open");
  });

  function formatDuration(sec) {
    const m = Math.floor(sec / 60), s = sec % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }

  function updatePlayButton() {
    if (state && state.running) {
      btnPlay.classList.add("running");
      const pname = state.runningProfile === "series_s" ? "Xbox Series S" : "Xbox Series X";
      playLabel.textContent = `RUNNING (${pname}) · ${formatDuration(state.elapsedSec || 0)}`;
      btnStop.classList.add("visible");
    } else {
      btnPlay.classList.remove("running");
      const pname = selectedProfile === "series_s" ? "Xbox Series S" : "Xbox Series X";
      playLabel.textContent = `PLAY - ${pname}`;
      btnStop.classList.remove("visible");
    }
  }

  function setDot(dotId, valId, ok, text) {
    const d = el(dotId);
    d.classList.toggle("ok", !!ok);
    d.classList.toggle("warn", !ok);
    el(valId).textContent = text;
  }

  function applyState(s) {
    state = s;
    if (s.profile && !s.running) {
      selectedProfile = s.profile === "series_s" ? "series_s" : "series_x";
      cardSx.classList.toggle("active", selectedProfile === "series_x");
      cardSs.classList.toggle("active", selectedProfile === "series_s");
    }

    setDot("dot-exe", "val-exe", s.exeExists, s.exeExists ? `Ready (${s.exeSizeMb} MB)` : "Missing kaixabank.exe");
    setDot("dot-cache", "val-cache", s.cacheReady, s.cacheReady ? `Active (${s.cacheFiles} files · ${s.cacheMb} MB)` : "Cold cache (1st run builds)");
    setDot("dot-game", "val-game", s.gameExeValid, s.gameExeValid ? "Configured" : "Select .exe");
    const presetsOk = s.presetSx && s.presetSs;
    setDot("dot-presets", "val-presets", presetsOk, presetsOk ? "2 / 2 Verified" : "Preset missing");

    const exeEl = el("exe-path");
    exeEl.textContent = s.gameExe ? s.gameExe : "Not configured — click Browse...";
    exeEl.title = s.gameExe || "";

    el("hw-info").textContent = `${s.gpu} · ${s.cpu} · ${s.ramGb} GB RAM`;

    const verPill = el("btn-version");
    const verText = el("ver-text");
    verPill.classList.toggle("update-ready", s.updateStatus === "available");
    if (s.updateStatus === "available") {
      verText.textContent = `${s.version} (${s.commit}) · Update ${s.latestTag} ↗`;
    } else if (s.updateStatus === "up_to_date") {
      verText.textContent = `${s.version} · ${s.commit} · Up to date`;
    } else if (s.updateStatus === "checking") {
      verText.textContent = `${s.version} · ${s.commit} · Checking...`;
    } else {
      verText.textContent = `${s.version} · ${s.commit}`;
    }

    const errEl = el("error-banner");
    if (s.lastError) {
      errEl.textContent = s.lastError;
      errEl.classList.add("visible");
    } else {
      errEl.classList.remove("visible");
    }

    if (s.running) {
      el("footer-status").textContent = `Session active · Logs: ${s.logExists ? "last_run.log (" + s.logKb + " KB)" : "pending"}`;
    } else if (s.lastExitCode !== null && s.lastExitCode !== undefined) {
      el("footer-status").textContent = `Last session exited (${s.lastExitCode}) · F2 Free Cursor · F9 Perf · F10 Settings`;
    } else {
      el("footer-status").textContent = "Ready · F2 Free Cursor · F9 Perf Panel · F10 Settings";
    }

    updatePlayButton();
  }

  if (window.chrome && window.chrome.webview) {
    window.chrome.webview.addEventListener("message", (ev) => {
      if (ev && ev.data) applyState(ev.data);
    });
  }

  post("ready");
  setTimeout(() => el("splash").classList.add("done"), 620);
})();
</script>
</body>
</html>
"####;
