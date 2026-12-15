pub const STUDIO_HTML: &str = r###"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover" />
<title>OmniDesk</title>
<style>
  :root {
    --bg: #09090b;
    --surface: rgba(18, 18, 21, 0.9);
    --surface-solid: #121215;
    --surface-2: rgba(255, 255, 255, 0.04);
    --surface-hover: rgba(255, 255, 255, 0.08);
    --border: rgba(255, 255, 255, 0.09);
    --border-hi: rgba(255, 255, 255, 0.18);
    --fg: #fafafa;
    --fg-2: #a1a1aa;
    --muted: #71717a;
    --inv-bg: #f4f4f5;
    --inv-fg: #09090b;
    --err: #f87171;
    --radius: 10px;
  }

  * {
    box-sizing: border-box;
    margin: 0;
    padding: 0;
    -webkit-tap-highlight-color: transparent;
    scrollbar-width: thin;
    scrollbar-color: rgba(255, 255, 255, 0.14) transparent;
  }
  *::-webkit-scrollbar { width: 4px; height: 4px; }
  *::-webkit-scrollbar-track { background: transparent; }
  *::-webkit-scrollbar-thumb { background: rgba(255, 255, 255, 0.14); border-radius: 999px; }

  html, body {
    width: 100%;
    height: 100dvh;
    overflow: hidden;
    background: var(--bg);
    color: var(--fg);
    font-family: -apple-system, BlinkMacSystemFont, "Inter", "SF Pro Text", "PingFang SC", system-ui, sans-serif;
    -webkit-font-smoothing: antialiased;
    user-select: none;
    touch-action: none;
  }

  /* Pure Monochrome Stage */
  #stage {
    position: fixed;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg);
    padding: 46px 8px 8px;
    transition: padding 0.2s ease;
  }
  body.zen #stage { padding: 4px; }
  body.panel-open:not(.mobile) #stage { padding-right: 328px; }

  #canvas-frame {
    position: relative;
    max-width: 100%;
    max-height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    border: 1px solid var(--border);
    overflow: hidden;
    background: #000;
  }

  canvas#screen {
    display: block;
    max-width: 100%;
    max-height: calc(100dvh - 62px);
    width: auto;
    height: auto;
    object-fit: contain;
    outline: none;
    transform-origin: 0 0;
    will-change: transform;
  }
  body.zen canvas#screen { max-height: calc(100dvh - 10px); }

  /* Virtual Trackpad Monochrome Pointer */
  #vcursor {
    position: fixed;
    left: 0;
    top: 0;
    width: 20px;
    height: 20px;
    pointer-events: none;
    z-index: 45;
    display: none;
    will-change: transform;
  }
  #vcursor.visible { display: block; }

  /* Single Minimal Monochrome Top Bar — Precision Concentric Squircle (R_out=9px, pad=3px, R_in=6px) */
  #topbar {
    position: fixed;
    top: calc(7px + env(safe-area-inset-top, 0px));
    left: 50%;
    transform: translateX(-50%);
    width: max-content;
    max-width: calc(100vw - 16px);
    height: 32px;
    padding: 3px;
    border-radius: 9px;
    background: rgba(17, 17, 20, 0.88);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    border: 1px solid rgba(255, 255, 255, 0.095);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.48), inset 0 1px 0 rgba(255, 255, 255, 0.05);
    display: flex;
    align-items: center;
    gap: 2px;
    z-index: 50;
    transition: opacity 0.18s ease, transform 0.18s ease, left 0.2s ease, border-color 0.2s ease;
  }
  #topbar.offline {
    border-color: rgba(255, 255, 255, 0.04);
    opacity: 0.78;
  }
  body.panel-open:not(.mobile) #topbar {
    left: calc(50% - 160px);
    max-width: calc(100vw - 340px);
  }
  body.zen #topbar {
    opacity: 0;
    pointer-events: none;
    transform: translateX(-50%) translateY(-14px);
  }

  #zen-pill {
    position: fixed;
    top: calc(7px + env(safe-area-inset-top, 0px));
    right: 10px;
    height: 26px;
    padding: 0 9px;
    border-radius: 7px;
    background: rgba(17, 17, 20, 0.88);
    border: 1px solid var(--border);
    color: var(--fg-2);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    display: none;
    align-items: center;
    cursor: pointer;
    z-index: 55;
  }
  #zen-pill:hover { color: var(--fg); border-color: var(--border-hi); }
  body.zen #zen-pill { display: inline-flex; }

  .sep {
    width: 1px;
    height: 14px;
    margin: 0 3px;
    background: rgba(255, 255, 255, 0.08);
    flex-shrink: 0;
  }

  #hud-monitors {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }
  .m-short { display: none; }

  .mbtn {
    border: none;
    background: transparent;
    color: #94949c;
    font-size: 11.5px;
    font-weight: 500;
    height: 24px;
    padding: 0 9px;
    border-radius: 6px;
    cursor: pointer;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
    transition: background 0.14s, color 0.14s, box-shadow 0.14s;
  }
  .mbtn:hover { color: var(--fg); background: rgba(255, 255, 255, 0.06); }
  .mbtn.active {
    background: rgba(255, 255, 255, 0.13);
    color: #ffffff;
    font-weight: 580;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.09), 0 1px 2px rgba(0, 0, 0, 0.35);
  }

  .stat-text {
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    padding: 0 6px;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .tbtn {
    height: 24px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid transparent;
    background: transparent;
    color: #94949c;
    font-size: 11.5px;
    font-weight: 500;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 0.14s, color 0.14s, border-color 0.14s;
  }
  .tbtn:hover { color: var(--fg); background: rgba(255, 255, 255, 0.06); }
  .tbtn.active {
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
    font-weight: 580;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.08);
  }
  .tbtn.icon { width: 25px; padding: 0; }

  /* Right-Side Customizable Floating Quick-Action Dock */
  #quick-dock {
    position: fixed;
    right: 10px;
    top: 50%;
    transform: translateY(-50%);
    width: 46px;
    padding: 3px;
    border-radius: 9px;
    background: rgba(17, 17, 20, 0.88);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    border: 1px solid rgba(255, 255, 255, 0.095);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.48), inset 0 1px 0 rgba(255, 255, 255, 0.05);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    z-index: 54;
    transition: right 0.2s cubic-bezier(0.16, 1, 0.3, 1), width 0.16s ease, opacity 0.18s ease;
  }
  body.panel-open:not(.mobile) #quick-dock {
    right: 330px;
  }
  #quick-dock.collapsed {
    width: 24px;
    right: 0;
    border-right: none;
    border-radius: 8px 0 0 8px;
    padding: 3px 2px;
  }
  body.panel-open:not(.mobile) #quick-dock.collapsed {
    right: 322px;
    border-radius: 8px;
    border-right: 1px solid rgba(255, 255, 255, 0.095);
  }
  #quick-dock.collapsed #qd-items,
  #quick-dock.collapsed #qd-edit,
  #quick-dock.collapsed #qd-grip,
  #quick-dock.collapsed .qd-sep {
    display: none;
  }

  #qd-grip {
    width: 100%;
    height: 11px;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: ns-resize;
    color: rgba(255, 255, 255, 0.24);
  }
  #qd-grip::before {
    content: "";
    width: 16px;
    height: 2px;
    border-radius: 2px;
    background: currentColor;
  }
  #qd-grip:hover { color: rgba(255, 255, 255, 0.55); }

  #qd-items {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
  }

  .qbtn {
    position: relative;
    width: 100%;
    height: 36px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: #94949c;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    cursor: pointer;
    font-family: inherit;
    transition: background 0.14s, color 0.14s;
  }
  .qbtn:hover {
    color: var(--fg);
    background: rgba(255, 255, 255, 0.06);
  }
  .qbtn.active {
    background: rgba(255, 255, 255, 0.13);
    color: #ffffff;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.09);
  }
  .qbtn.active::after {
    content: "";
    position: absolute;
    right: 2px;
    top: 10px;
    bottom: 10px;
    width: 2px;
    border-radius: 2px;
    background: #fafafa;
  }
  .qbtn-lbl {
    font-size: 9.5px;
    font-weight: 550;
    line-height: 1;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }
  .qd-sep {
    width: 24px;
    height: 1px;
    margin: 2px 0;
    background: rgba(255, 255, 255, 0.08);
  }
  .qmini {
    width: 100%;
    height: 22px;
    border: none;
    border-radius: 5px;
    background: transparent;
    color: var(--muted);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 0.14s, color 0.14s;
  }
  .qmini:hover, .qmini.active {
    color: var(--fg);
    background: rgba(255, 255, 255, 0.08);
  }

  /* Quick-Dock Item Customizer Popover */
  #qd-picker {
    position: fixed;
    right: 64px;
    top: 50%;
    transform: translateY(-50%);
    width: 224px;
    padding: 10px;
    border-radius: 10px;
    background: var(--surface-solid);
    border: 1px solid var(--border-hi);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.65);
    display: none;
    flex-direction: column;
    gap: 8px;
    z-index: 56;
  }
  #qd-picker.open { display: flex; }
  body.panel-open:not(.mobile) #qd-picker {
    right: 384px;
  }
  .qd-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 5px;
  }
  .qd-opt {
    height: 28px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: rgba(255, 255, 255, 0.03);
    color: var(--fg-2);
    font-size: 11px;
    font-weight: 500;
    display: flex;
    align-items: center;
    justify-content: space-between;
    cursor: pointer;
    font-family: inherit;
    transition: background 0.12s, color 0.12s, border-color 0.12s;
  }
  .qd-opt:hover { color: var(--fg); border-color: var(--border-hi); }
  .qd-opt.pinned {
    background: rgba(255, 255, 255, 0.13);
    border-color: rgba(255, 255, 255, 0.28);
    color: #ffffff;
    font-weight: 600;
  }

  .pin-chip {
    height: 20px;
    padding: 0 6px;
    border-radius: 5px;
    border: 1px solid var(--border);
    background: transparent;
    color: var(--muted);
    font-size: 10px;
    cursor: pointer;
    flex-shrink: 0;
  }
  .pin-chip:hover { color: var(--fg); border-color: var(--border-hi); }
  .pin-chip.pinned {
    background: rgba(255, 255, 255, 0.12);
    color: var(--fg);
    border-color: rgba(255, 255, 255, 0.24);
  }

  /* Drag-and-Drop File Transfer Overlay */
  #drop-mask {
    position: fixed;
    inset: 12px;
    z-index: 170;
    border-radius: 10px;
    border: 1.5px dashed rgba(255, 255, 255, 0.45);
    background: rgba(9, 9, 11, 0.76);
    backdrop-filter: blur(8px);
    display: none;
    align-items: center;
    justify-content: center;
    color: var(--fg);
    font-size: 13px;
    font-weight: 550;
    pointer-events: none;
  }
  #drop-mask.open { display: flex; }

  /* Mobile-Only Touch Bar (hidden on desktop!) */
  #touch-bar {
    display: none;
  }

  #key-strip {
    position: fixed;
    bottom: calc(56px + env(safe-area-inset-bottom, 0px));
    left: 50%;
    transform: translateX(-50%);
    padding: 4px 6px;
    border-radius: 999px;
    background: var(--surface);
    border: 1px solid var(--border-hi);
    display: none;
    align-items: center;
    gap: 4px;
    z-index: 49;
    max-width: calc(100vw - 12px);
    overflow-x: auto;
  }
  #key-strip.open { display: flex; }
  .kchip {
    padding: 4px 9px;
    border-radius: 999px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--fg);
    font-size: 11px;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    cursor: pointer;
    white-space: nowrap;
  }
  .kchip:active { background: var(--inv-bg); color: var(--inv-fg); }

  /* Minimal Monochrome Side Panel (Closed by Default) */
  #backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    z-index: 58;
    display: none;
  }
  body.mobile.panel-open #backdrop { display: block; }

  aside#panel {
    position: fixed;
    top: 52px;
    right: 10px;
    bottom: 10px;
    width: 312px;
    background: var(--surface-solid);
    border: 1px solid var(--border);
    border-radius: 12px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    z-index: 60;
    transform: translateX(340px);
    opacity: 0;
    pointer-events: none;
    transition: transform 0.2s cubic-bezier(0.16, 1, 0.3, 1), opacity 0.16s ease;
  }
  body.panel-open aside#panel {
    transform: translateX(0);
    opacity: 1;
    pointer-events: auto;
  }

  .panel-head {
    padding: 10px 12px;
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .seg {
    display: flex;
    background: rgba(255, 255, 255, 0.04);
    padding: 2px;
    border-radius: 8px;
    border: 1px solid var(--border);
    gap: 2px;
  }
  .seg button {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--fg-2);
    font-size: 11.5px;
    font-weight: 500;
    height: 25px;
    padding: 0 9px;
    border-radius: 6px;
    cursor: pointer;
    white-space: nowrap;
    transition: background 0.12s, color 0.12s;
  }
  .seg button:hover { color: var(--fg); }
  .seg button.active {
    background: var(--inv-bg);
    color: var(--inv-fg);
    font-weight: 600;
  }

  .pane {
    flex: 1;
    overflow-y: auto;
    padding: 12px;
    display: none;
    flex-direction: column;
    gap: 10px;
    touch-action: pan-y;
  }
  .pane.active { display: flex; }

  /* 2x2 Spatial Screen Map */
  #minimap {
    position: relative;
    width: 100%;
    height: 156px;
    background: #0c0c0e;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
    flex-shrink: 0;
  }
  .mnode {
    position: absolute;
    border-radius: 5px;
    border: 1px solid rgba(255, 255, 255, 0.2);
    background-color: #18181b;
    background-size: cover;
    background-position: center;
    padding: 5px 6px;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    overflow: hidden;
    transition: border-color 0.14s;
  }
  .mnode::before {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, rgba(9,9,11,0.82) 0%, rgba(9,9,11,0.22) 48%, rgba(9,9,11,0.9) 100%);
    pointer-events: none;
  }
  .mnode > * { position: relative; z-index: 1; }
  .mnode:hover { border-color: rgba(255, 255, 255, 0.5); }
  .mnode.active {
    border: 1.5px solid #fafafa;
  }
  .mnode-name { font-size: 10.5px; font-weight: 600; color: #fafafa; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .mnode-res { font-size: 9.5px; color: var(--fg-2); font-variant-numeric: tabular-nums; }

  .group {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
  }
  .sub { color: var(--muted); font-size: 11px; line-height: 1.4; }

  .inp {
    width: 100%;
    background: #09090b;
    border: 1px solid var(--border);
    border-radius: 7px;
    padding: 6px 9px;
    color: var(--fg);
    font-size: 12px;
    outline: none;
    font-family: inherit;
    user-select: text;
  }
  .inp:focus { border-color: var(--fg-2); }

  .btn {
    height: 28px;
    padding: 0 10px;
    border-radius: 7px;
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--fg);
    font-size: 11.5px;
    font-weight: 500;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    white-space: nowrap;
    transition: background 0.12s, border-color 0.12s;
  }
  .btn:hover { background: var(--surface-hover); border-color: var(--border-hi); }
  .btn.solid {
    background: var(--inv-bg);
    color: var(--inv-fg);
    border-color: transparent;
    font-weight: 600;
  }
  .btn.solid:hover { background: #ffffff; }

  /* Monochrome Toggle Switch */
  .sw {
    position: relative;
    width: 34px;
    height: 19px;
    flex-shrink: 0;
    display: inline-block;
  }
  .sw input { opacity: 0; width: 0; height: 0; }
  .sw-track {
    position: absolute;
    inset: 0;
    cursor: pointer;
    background: #27272a;
    border-radius: 999px;
    transition: 0.16s ease;
  }
  .sw-track::before {
    content: "";
    position: absolute;
    width: 13px;
    height: 13px;
    left: 3px;
    top: 3px;
    border-radius: 50%;
    background: #a1a1aa;
    transition: 0.16s ease;
  }
  .sw input:checked + .sw-track { background: var(--inv-bg); }
  .sw input:checked + .sw-track::before {
    transform: translateX(15px);
    background: var(--inv-fg);
  }

  /* Monochrome Modals (Auth Gate & Clipboard) */
  .modal-mask {
    position: fixed;
    inset: 0;
    z-index: 180;
    background: rgba(9, 9, 11, 0.8);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    display: none;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .modal-mask.open { display: flex; }
  .modal-box {
    width: 100%;
    max-width: 360px;
    background: var(--surface-solid);
    border: 1px solid var(--border-hi);
    border-radius: 14px;
    padding: 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .otp-grid {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 6px;
    width: 100%;
  }
  .otp-digit {
    width: 100%;
    height: 42px;
    border-radius: 8px;
    border: 1px solid var(--border-hi);
    background: #09090b;
    color: var(--fg);
    font-size: 18px;
    font-weight: 600;
    text-align: center;
    outline: none;
    font-variant-numeric: tabular-nums;
  }
  .otp-digit:focus { border-color: var(--fg); }

  .qr-box {
    width: 104px;
    height: 104px;
    border-radius: 8px;
    overflow: hidden;
    background: #fff;
    padding: 5px;
    flex-shrink: 0;
  }
  .qr-box svg { width: 100%; height: 100%; display: block; }

  /* Subtle Monochrome Toast */
  #toast {
    position: fixed;
    top: calc(50px + env(safe-area-inset-top, 0px));
    left: 50%;
    transform: translateX(-50%) translateY(-6px);
    padding: 5px 12px;
    border-radius: 999px;
    background: #18181b;
    border: 1px solid var(--border-hi);
    color: var(--fg);
    font-size: 11.5px;
    z-index: 220;
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.16s ease, transform 0.16s ease;
  }
  #toast.show {
    opacity: 1;
    transform: translateX(-50%) translateY(0);
  }

  #mobile-ime {
    position: fixed;
    opacity: 0;
    pointer-events: none;
    left: -9999px;
    top: 0;
    width: 1px;
    height: 1px;
  }

  @media (max-width: 1080px) {
    .m-full { display: none; }
    .m-short { display: inline; }
  }

  @media (max-width: 900px) {
    .desktop-only { display: none !important; }
    #stage { padding: 48px 4px 56px; }
    canvas#screen { max-height: calc(100dvh - 108px); }
    #topbar,
    body.panel-open #topbar {
      left: 50%;
      max-width: calc(100vw - 12px);
      height: 32px;
      padding: 3px;
      gap: 2px;
    }
    .mbtn { height: 24px; padding: 0 8px; font-size: 11px; }
    #touch-bar {
      position: fixed;
      bottom: calc(8px + env(safe-area-inset-bottom, 0px));
      left: 50%;
      transform: translateX(-50%);
      width: max-content;
      max-width: calc(100vw - 12px);
      height: 34px;
      padding: 3px;
      border-radius: 9px;
      background: rgba(17, 17, 20, 0.88);
      backdrop-filter: blur(20px);
      -webkit-backdrop-filter: blur(20px);
      border: 1px solid rgba(255, 255, 255, 0.095);
      display: flex;
      align-items: center;
      gap: 2px;
      z-index: 48;
      overflow-x: auto;
    }
    #quick-dock {
      right: 6px;
      width: 42px;
    }
    #qd-picker {
      right: 54px;
      width: 212px;
    }
    body.zen #touch-bar { display: none; }
    aside#panel {
      top: auto;
      left: 0;
      right: 0;
      bottom: 0;
      width: 100%;
      height: 68dvh;
      max-height: 76dvh;
      border-radius: 16px 16px 0 0;
      border-left: none;
      border-right: none;
      border-bottom: none;
      padding-bottom: env(safe-area-inset-bottom, 0px);
      transform: translateY(105%);
    }
    body.panel-open aside#panel {
      transform: translateY(0);
      opacity: 1;
      pointer-events: auto;
    }
  }
  /* Cross-Monitor Drag-and-Drop Window Manager Modal */
  #win-modal .wm-box {
    width: min(960px, 94vw);
    max-height: min(84dvh, 720px);
    background: rgba(14, 14, 17, 0.94);
    backdrop-filter: blur(22px);
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 14px;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 11px;
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.65);
    overflow: hidden;
  }
  .wm-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  .wm-title-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .wm-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--fg);
  }
  .wm-hint {
    font-size: 11px;
    color: var(--muted);
  }
  .wm-actions {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }
  .wm-cage-btn {
    height: 28px;
    padding: 0 10px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--fg-2);
    font-size: 11.5px;
    font-weight: 500;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    transition: all 0.14s;
  }
  .wm-cage-btn .dot {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    background: #52525b;
  }
  .wm-cage-btn.on {
    border-color: rgba(74, 222, 128, 0.55);
    background: rgba(34, 197, 94, 0.16);
    color: #dcfce7;
  }
  .wm-cage-btn.on .dot {
    background: #4ade80;
    box-shadow: 0 0 8px rgba(74, 222, 128, 0.8);
  }
  .wm-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    overflow-y: auto;
    padding-right: 2px;
    flex: 1;
    min-height: 220px;
  }
  .wm-mon {
    background: rgba(24, 24, 27, 0.78);
    border: 1px solid rgba(255, 255, 255, 0.09);
    border-radius: 11px;
    padding: 9px 10px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-height: 155px;
    transition: border-color 0.14s, background-color 0.14s, box-shadow 0.14s;
  }
  .wm-mon.current {
    border-color: rgba(122, 179, 255, 0.5);
    background: rgba(24, 30, 42, 0.72);
  }
  .wm-mon.drag-over {
    border-color: #60a5fa;
    background: rgba(59, 130, 246, 0.16);
    box-shadow: inset 0 0 0 1px rgba(96, 165, 250, 0.45);
  }
  .wm-mon-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding-bottom: 5px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.07);
  }
  .wm-mon-name {
    font-size: 12px;
    font-weight: 600;
    color: #fafafa;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }
  .wm-mon-name:hover { text-decoration: underline; }
  .wm-badge {
    font-size: 10px;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(96, 165, 250, 0.22);
    border: 1px solid rgba(96, 165, 250, 0.45);
    color: #dbeafe;
    font-weight: 500;
  }
  .wm-mon-meta {
    font-size: 10.5px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .wm-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
    flex: 1;
  }
  .wm-empty {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 11px;
    color: rgba(161, 161, 170, 0.55);
    border: 1px dashed rgba(255, 255, 255, 0.08);
    border-radius: 8px;
    min-height: 62px;
  }
  .wm-win {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 8px;
    background: rgba(39, 39, 42, 0.72);
    border: 1px solid rgba(255, 255, 255, 0.08);
    cursor: grab;
    transition: background 0.12s, border-color 0.12s, opacity 0.12s;
    user-select: none;
  }
  .wm-win:hover {
    background: rgba(54, 54, 60, 0.88);
    border-color: rgba(255, 255, 255, 0.2);
  }
  .wm-win.active {
    border-color: rgba(147, 197, 253, 0.45);
    background: rgba(37, 52, 74, 0.55);
  }
  .wm-win.dragging {
    opacity: 0.42;
    cursor: grabbing;
  }
  .wm-win-left {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 1;
  }
  .wm-app-dot {
    width: 22px;
    height: 22px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.09);
    color: #e4e4e7;
    font-size: 10.5px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    text-transform: uppercase;
  }
  .wm-win-info {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 1px;
  }
  .wm-win-title {
    font-size: 11.5px;
    color: #f4f4f5;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .wm-win-sub {
    font-size: 10px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .wm-win-ops {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .wm-op {
    height: 22px;
    padding: 0 6px;
    border-radius: 6px;
    border: 1px solid rgba(255, 255, 255, 0.1);
    background: rgba(255, 255, 255, 0.05);
    color: var(--fg-2);
    font-size: 10.5px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .wm-op:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #fff;
  }
  .wm-op.pull {
    border-color: rgba(96, 165, 250, 0.35);
    color: #bfdbfe;
  }
  .wm-op.danger:hover {
    background: rgba(239, 68, 68, 0.25);
    border-color: rgba(248, 113, 113, 0.5);
    color: #fecaca;
  }
  @media (max-width: 720px) {
    .wm-grid { grid-template-columns: 1fr; }
  }
</style>
</head>
<body>
<input id="mobile-ime" type="text" autocomplete="off" autocapitalize="off" autocorrect="off" />
<div id="toast"></div>

<!-- Unfamiliar IP Login Modal -->
<div class="modal-mask" id="auth-gate">
  <div class="modal-box">
    <div style="font-size:15px;font-weight:600;text-align:center;">设备验证</div>
    <div class="sub" id="auth-ip-note" style="text-align:center;">陌生 IP 首次连接需验证密码与 2FA，通过后自动记住该 IP</div>
    <input class="inp" id="auth-password" type="password" style="height:36px;padding:0 11px;" placeholder="登录密码" />
    <div id="otp-wrap" style="display:flex;flex-direction:column;gap:5px;">
      <span class="sub">6 位动态口令 (2FA)</span>
      <div class="otp-grid" id="otp-grid">
        <input class="otp-digit" type="text" inputmode="numeric" maxlength="1" />
        <input class="otp-digit" type="text" inputmode="numeric" maxlength="1" />
        <input class="otp-digit" type="text" inputmode="numeric" maxlength="1" />
        <input class="otp-digit" type="text" inputmode="numeric" maxlength="1" />
        <input class="otp-digit" type="text" inputmode="numeric" maxlength="1" />
        <input class="otp-digit" type="text" inputmode="numeric" maxlength="1" />
      </div>
    </div>
    <div id="auth-err" style="color:var(--err);font-size:11.5px;min-height:15px;text-align:center;"></div>
    <div style="display:flex;gap:6px;">
      <button class="btn solid" id="btn-auth-submit" style="flex:1;height:34px;">确认登录</button>
      <button class="btn" id="btn-auth-cancel" style="height:34px;display:none;">关闭</button>
    </div>
  </div>
</div>

<!-- Cross-Monitor Window Drag Manager Modal -->
<div class="modal-mask" id="win-modal">
  <div class="wm-box" onclick="event.stopPropagation()">
    <div class="wm-head">
      <div class="wm-title-wrap">
        <span class="wm-title">跨屏窗口管理</span>
        <span class="wm-hint">拖拽窗口卡片到任意屏幕 · Alt+W</span>
      </div>
      <div class="wm-actions">
        <button class="wm-cage-btn" id="btn-wm-cage" title="开启后，远端新弹出的窗口/对话框将自动拉到你当前查看的屏幕">
          <span class="dot"></span>
          <span id="wm-cage-label">弹窗锁定当前屏：关</span>
        </button>
        <input class="inp" id="wm-filter" type="text" placeholder="筛选窗口..." style="width:130px;height:28px;padding:0 8px;font-size:11.5px;" />
        <button class="btn" id="btn-wm-refresh">刷新</button>
        <button class="btn" id="btn-wm-close">关闭</button>
      </div>
    </div>
    <div class="wm-grid" id="wm-grid"></div>
  </div>
</div>

<!-- Minimal Clipboard Modal -->
<div class="modal-mask" id="clip-modal">
  <div class="modal-box" onclick="event.stopPropagation()">
    <div class="row">
      <b style="font-size:13px;">剪贴板</b>
      <button class="btn" id="btn-clip-pull">读取远端</button>
    </div>
    <textarea class="inp" id="clip-textarea" rows="4" style="resize:none;line-height:1.45;" placeholder="输入或粘贴文本..."></textarea>
    <div style="display:flex;gap:6px;">
      <button class="btn" id="btn-clip-copy" style="flex:1;">复制</button>
      <button class="btn" id="btn-clip-type" style="flex:1;">直接输入</button>
      <button class="btn solid" id="btn-clip-push" style="flex:1;">写入远端</button>
    </div>
  </div>
</div>

<!-- Monochrome Virtual Pointer for Mobile Trackpad Mode -->
<div id="vcursor">
  <svg viewBox="0 0 24 24" width="20" height="20">
    <path d="M4 3l15 7.5-6.5 2L10 19z" fill="#18181b" stroke="#fafafa" stroke-width="1.8" stroke-linejoin="round"/>
  </svg>
</div>

<!-- Minimal Corner Restore Pill when Top Bar is Hidden -->
<button id="zen-pill" title="显示顶栏">
  <span id="zen-fps">60 fps</span>
</button>

<!-- Drag-and-Drop File Transfer Overlay -->
<div id="drop-mask">松开鼠标上传文件至远端 下载/OmniDesk（自动复制远端路径）</div>
<input id="file-picker" type="file" multiple style="display:none;" />

<!-- Single Clean Monochrome Top Bar (Monitor Switcher + FPS + View Controls) -->
<header id="topbar">
  <div id="hud-monitors"></div>
  <span class="sep"></span>
  <span class="stat-text" id="st-stat" title="实时帧率">0 fps</span>
  <span class="sep"></span>
  <button class="tbtn icon" id="btn-win-mgr" title="跨屏窗口管理 (Alt+W)">
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="8" height="8" rx="1.5"/><rect x="13" y="3" width="8" height="8" rx="1.5"/><rect x="3" y="13" width="8" height="8" rx="1.5"/><rect x="13" y="13" width="8" height="8" rx="1.5"/></svg>
  </button>
  <button class="tbtn icon" id="btn-fs" title="全屏">
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/></svg>
  </button>
  <button class="tbtn icon" id="btn-zen" title="隐藏顶栏">
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="m18 15-6-6-6 6"/></svg>
  </button>
  <button class="tbtn icon" id="btn-panel" title="设置与插件">
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="18" x2="20" y2="18"/><circle cx="8" cy="6" r="2" fill="currentColor"/><circle cx="16" cy="12" r="2" fill="currentColor"/><circle cx="10" cy="18" r="2" fill="currentColor"/></svg>
  </button>
</header>

<!-- Right-Side Customizable Floating Quick-Action Pod -->
<aside id="quick-dock" aria-label="快捷悬浮栏">
  <div id="qd-grip" title="上下拖动调整悬浮栏位置"></div>
  <div id="qd-items"></div>
  <div class="qd-sep"></div>
  <button class="qmini" id="qd-edit" title="自选添加/移除右侧常用悬浮按钮">
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>
  </button>
  <button class="qmini" id="qd-fold" title="贴边收起/展开悬浮栏">
    <svg id="qd-fold-ico" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>
  </button>
</aside>

<!-- Selector Popover to Choose What Appears in the Right Floating Dock -->
<div id="qd-picker">
  <div class="row">
    <b style="font-size:12px;">右侧悬浮快捷项</b>
    <span class="sub">点击增删</span>
  </div>
  <div class="qd-grid" id="qd-grid"></div>
</div>

<!-- Remote Monitor Stage -->
<main id="stage">
  <div id="canvas-frame">
    <canvas id="screen" width="1280" height="720" tabindex="0"></canvas>
  </div>
</main>

<!-- Special Key Strip for Mobile Soft Keyboard -->
<div id="key-strip">
  <button class="kchip" data-key="Escape">Esc</button>
  <button class="kchip" data-key="Tab">Tab</button>
  <button class="kchip" data-key="Enter">Enter</button>
  <button class="kchip" data-key="Backspace">⌫</button>
  <button class="kchip" data-key="ArrowUp">↑</button>
  <button class="kchip" data-key="ArrowDown">↓</button>
  <button class="kchip" data-key="ArrowLeft">←</button>
  <button class="kchip" data-key="ArrowRight">→</button>
</div>

<!-- Mobile-Only Touch Control Bar -->
<nav id="touch-bar">
  <button class="tbtn active" id="btn-touch-mode">直触</button>
  <button class="tbtn" id="btn-rclick">右键</button>
  <button class="tbtn" id="btn-kbd">键盘</button>
  <button class="tbtn" id="btn-ime-mob">EN</button>
  <button class="tbtn" id="btn-clip-mob">剪贴</button>
  <button class="tbtn" id="btn-zoom">1.0×</button>
</nav>

<div id="backdrop"></div>

<!-- Minimal Monochrome Settings Panel -->
<aside id="panel">
  <div class="panel-head">
    <div class="seg" style="flex:1;">
      <button class="tab-btn active" data-tab="p-display">显示</button>
      <button class="tab-btn" data-tab="p-access">访问</button>
      <button class="tab-btn" data-tab="p-system">插件</button>
    </div>
    <button class="tbtn icon" id="btn-close-panel" title="关闭">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M18 6 6 18M6 6l12 12"/></svg>
    </button>
  </div>

  <!-- Tab 1: Display Layout, Quality & Frame Rate -->
  <section class="pane active" id="p-display">
    <div id="minimap"></div>
    <div class="group">
      <div class="row">
        <span>画质</span>
        <div class="seg" id="seg-quality">
          <button data-q="2" class="active">原画</button>
          <button data-q="1">均衡</button>
          <button data-q="3">省流</button>
        </div>
      </div>
      <div class="row">
        <span>帧率上限</span>
        <div class="seg" id="seg-fps">
          <button data-fps="30">30</button>
          <button data-fps="60" class="active">60</button>
          <button data-fps="120">120</button>
        </div>
      </div>
    </div>
    <div class="group" id="mon-list"></div>
  </section>

  <!-- Tab 2: Access Control (Trusted IPs + Password + 2FA) -->
  <section class="pane" id="p-access">
    <div class="group">
      <div class="row">
        <span>本机 IP <code id="sec-your-ip">--</code></span>
        <span class="sub" id="sec-count">0 台设备</span>
      </div>
      <div id="device-list" style="display:flex;flex-direction:column;gap:5px;"></div>
      <div style="display:flex;gap:5px;">
        <input class="inp" id="manual-ip-input" placeholder="添加信任 IP" />
        <button class="btn solid" id="btn-add-ip">添加</button>
      </div>
      <div id="pending-ips" class="sub"></div>
    </div>

    <div class="group">
      <div class="row">
        <span>登录密码</span>
        <span class="sub" id="pw-hint"></span>
      </div>
      <div style="display:flex;gap:5px;">
        <input class="inp" id="new-pw-input" type="password" placeholder="新密码 (≥4位)" />
        <button class="btn solid" id="btn-save-pw">保存</button>
      </div>
    </div>

    <div class="group">
      <div class="row">
        <span>2FA 动态口令</span>
        <label class="sw">
          <input type="checkbox" id="chk-totp-en" checked />
          <span class="sw-track"></span>
        </label>
      </div>
      <div style="display:flex;gap:10px;align-items:center;">
        <div class="qr-box" id="totp-qr"></div>
        <div style="display:flex;flex-direction:column;gap:6px;min-width:0;flex:1;">
          <code id="totp-secret" title="点击复制完整密钥" style="background:#09090b;padding:6px 8px;border-radius:6px;font-size:10.5px;line-height:1.45;cursor:pointer;border:1px solid var(--border);user-select:all;letter-spacing:0.02em;">--</code>
          <div style="display:flex;gap:5px;">
            <button class="btn" id="btn-preview-auth" style="flex:1;">预览</button>
            <button class="btn" id="btn-rotate-totp" style="flex:1;">重置</button>
          </div>
        </div>
      </div>
      <div class="row" style="border-top:1px solid var(--border);padding-top:7px;">
        <span class="sub">本机 127.0.0.1 也需验证</span>
        <label class="sw">
          <input type="checkbox" id="chk-totp-loopback" />
          <span class="sw-track"></span>
        </label>
      </div>
    </div>
  </section>

  <!-- Tab 3: Practical Workstation Plugins, File Portal, Chords & Optional AI Assist -->
  <section class="pane" id="p-system">
    <div class="group">
      <div class="row">
        <span>实用工具</span>
        <span class="sub">拖拽文件到画面可直接上传</span>
      </div>
      <div style="display:grid;grid-template-columns:1fr 1fr;gap:5px;">
        <button class="btn" id="btn-snap-png">原画无损截屏</button>
        <button class="btn" id="btn-pick-file">上传文件</button>
      </div>
      <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:5px;">
        <button class="btn chord-btn" data-chord="alt_tab">Alt+Tab</button>
        <button class="btn chord-btn" data-chord="super">Super</button>
        <button class="btn chord-btn" data-chord="terminal">开终端</button>
      </div>
      <div id="recent-files" style="display:none;flex-direction:column;gap:4px;border-top:1px solid var(--border);padding-top:6px;"></div>
    </div>
    <div class="group" id="plugin-list"></div>
    <div class="group">
      <div class="row">
        <span>视觉辅助</span>
        <span class="sub" id="dx-state">--</span>
      </div>
      <input class="inp" id="ai-input" placeholder="输入点击目标或画面问题..." />
      <div style="display:flex;gap:6px;">
        <button class="btn solid" id="btn-dx-act" style="flex:1;">视觉点击</button>
        <button class="btn" id="btn-vlm-ask" style="flex:1;">画面问答</button>
      </div>
      <div class="sub" id="ai-out" style="display:none;white-space:pre-wrap;word-break:break-word;user-select:text;color:var(--fg-2);"></div>
    </div>
  </section>
</aside>

<script>
(() => {
  const params = new URLSearchParams(location.search);
  const isPopout = params.get('popout') === '1';

  let wasMobile = window.innerWidth <= 900;
  function syncViewport() {
    const mobile = window.innerWidth <= 900;
    document.body.classList.toggle('mobile', mobile);
    if (mobile && !wasMobile) {
      document.body.classList.remove('panel-open');
      const pb = document.getElementById('btn-panel');
      if (pb) pb.classList.remove('active');
    }
    wasMobile = mobile;
    if (isPopout) document.body.classList.add('zen');
  }
  syncViewport();
  window.addEventListener('resize', syncViewport);

  let currentMon = parseInt(params.get('monitor') || '0', 10) || 0;
  let monitors = [];
  let ws = null;
  let reconnectTimer = null;
  let reconnectDelay = 700;
  let isAuthenticated = false;
  let trackpadMode = false;
  let qualityTier = 2; // 2=Lossless, 1=Balanced, 3=LowBw

  let zoomScale = 1.0, panX = 0, panY = 0;
  let vcurX = 640, vcurY = 360;

  const canvas = document.getElementById('screen');
  const ctx = canvas.getContext('2d', { alpha: false, desynchronized: true });
  const vcursorEl = document.getElementById('vcursor');
  let imgData = null;
  let imgU32 = null;
  const lz4Scratch = new Uint8Array(64 * 64 * 4 + 256);

  let frameCounter = 0;
  let byteCounter = 0;
  let lastDecMs = 0;
  let serverRttMs = 0;
  let thumbEpoch = Date.now();
  let toastTimer = null;

  function showToast(msg) {
    const el = document.getElementById('toast');
    if (!el) return;
    el.textContent = msg;
    el.classList.add('show');
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => el.classList.remove('show'), 1800);
  }

  setInterval(() => {
    const kbps = byteCounter / 1024;
    const rateStr = kbps >= 1024 ? `${(kbps / 1024).toFixed(1)} MB/s` : `${kbps.toFixed(0)} KB/s`;
    const statEl = document.getElementById('st-stat');
    statEl.textContent = `${frameCounter} fps`;
    statEl.title = `${rateStr} · 解码 ${lastDecMs.toFixed(2)}ms · RTT ${serverRttMs ? serverRttMs.toFixed(1) + 'ms' : '<1ms'}`;
    document.getElementById('zen-fps').textContent = `${frameCounter} fps`;
    frameCounter = 0;
    byteCounter = 0;
  }, 1000);

  function applyZoomTransform() {
    if (zoomScale <= 1.01) {
      zoomScale = 1.0; panX = 0; panY = 0;
      canvas.style.transform = '';
    } else {
      canvas.style.transform = `translate(${panX}px, ${panY}px) scale(${zoomScale})`;
    }
    const zBtn = document.getElementById('btn-zoom');
    if (zBtn) zBtn.textContent = `${zoomScale.toFixed(1)}×`;
    updateVirtualCursorDom();
  }

  function updateVirtualCursorDom() {
    if (!trackpadMode) {
      vcursorEl.classList.remove('visible');
      return;
    }
    const r = canvas.getBoundingClientRect();
    if (r.width < 10 || r.height < 10) return;
    const sx = r.left + (vcurX / Math.max(1, canvas.width)) * r.width;
    const sy = r.top + (vcurY / Math.max(1, canvas.height)) * r.height;
    vcursorEl.classList.add('visible');
    vcursorEl.style.transform = `translate3d(${sx}px, ${sy}px, 0)`;
  }

  function ensureCanvasSize(w, h) {
    if (!imgData || canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      vcurX = Math.min(w - 1, Math.round(w * 0.5));
      vcurY = Math.min(h - 1, Math.round(h * 0.5));
      imgData = ctx.createImageData(w, h);
      imgU32 = new Uint32Array(imgData.data.buffer);
      imgU32.fill(0xff000000);
      updateVirtualCursorDom();
    }
  }

  function lz4DecompressBlock(src, dst) {
    let s = 0, d = 0, sLen = src.length;
    while (s < sLen) {
      const token = src[s++];
      let litLen = token >>> 4;
      if (litLen === 15) {
        let b;
        do { b = src[s++]; litLen += b; } while (b === 255 && s < sLen);
      }
      for (let i = 0; i < litLen; i++) dst[d++] = src[s++];
      if (s >= sLen) break;
      const offset = src[s] | (src[s + 1] << 8);
      s += 2;
      let matchLen = (token & 0x0f) + 4;
      if (matchLen === 19) {
        let b;
        do { b = src[s++]; matchLen += b; } while (b === 255 && s < sLen);
      }
      let m = d - offset;
      for (let i = 0; i < matchLen; i++) dst[d++] = dst[m++];
    }
    return d;
  }

  const indexR = new Uint8Array(64);
  const indexG = new Uint8Array(64);
  const indexB = new Uint8Array(64);

  function decodeQoiRect(qoi, qLen, out32, stridePx, x0, y0, w, h) {
    indexR.fill(0); indexG.fill(0); indexB.fill(0);
    let pr = 0, pg = 0, pb = 0, run = 0, p = 0;
    for (let dy = 0; dy < h; dy++) {
      let rowOff = (y0 + dy) * stridePx + x0;
      for (let dx = 0; dx < w; dx++) {
        if (run > 0) {
          run--;
        } else if (p < qLen) {
          const b1 = qoi[p++];
          if (b1 === 0xfe) {
            pr = qoi[p++]; pg = qoi[p++]; pb = qoi[p++];
            const hIdx = (pr * 3 + pg * 5 + pb * 7 + 2805) & 63;
            indexR[hIdx] = pr; indexG[hIdx] = pg; indexB[hIdx] = pb;
          } else {
            const tag = b1 & 0xc0;
            if (tag === 0x00) {
              const hIdx = b1 & 0x3f;
              pr = indexR[hIdx]; pg = indexG[hIdx]; pb = indexB[hIdx];
            } else if (tag === 0x40) {
              pr = (pr + (((b1 >> 4) & 3) - 2)) & 255;
              pg = (pg + (((b1 >> 2) & 3) - 2)) & 255;
              pb = (pb + ((b1 & 3) - 2)) & 255;
              const hIdx = (pr * 3 + pg * 5 + pb * 7 + 2805) & 63;
              indexR[hIdx] = pr; indexG[hIdx] = pg; indexB[hIdx] = pb;
            } else if (tag === 0x80) {
              const b2 = qoi[p++];
              const vg = (b1 & 0x3f) - 32;
              pr = (pr + vg - 8 + ((b2 >> 4) & 0x0f)) & 255;
              pg = (pg + vg) & 255;
              pb = (pb + vg - 8 + (b2 & 0x0f)) & 255;
              const hIdx = (pr * 3 + pg * 5 + pb * 7 + 2805) & 63;
              indexR[hIdx] = pr; indexG[hIdx] = pg; indexB[hIdx] = pb;
            } else {
              run = b1 & 0x3f;
            }
          }
        }
        out32[rowOff + dx] = (0xff000000 | (pb << 16) | (pg << 8) | pr) >>> 0;
      }
    }
  }

  const sub32 = new Uint32Array(32 * 32);
  let wholeLz4Buf = null;
  const ackBuf = new ArrayBuffer(8);
  const ackDv = new DataView(ackBuf);

  let rafPresentId = 0;
  let dirtyBBox = null;
  let dirtySmallRects = [];

  function presentPendingCanvas() {
    rafPresentId = 0;
    if (!imgData) return;
    if (dirtySmallRects !== null && dirtySmallRects.length > 0 && dirtySmallRects.length <= 20) {
      for (let i = 0; i < dirtySmallRects.length; i++) {
        const r = dirtySmallRects[i];
        ctx.putImageData(imgData, 0, 0, r[0], r[1], r[2], r[3]);
      }
    } else if (dirtyBBox) {
      ctx.putImageData(
        imgData,
        0,
        0,
        dirtyBBox[0],
        dirtyBBox[1],
        dirtyBBox[2] - dirtyBBox[0],
        dirtyBBox[3] - dirtyBBox[1]
      );
    }
    dirtyBBox = null;
    dirtySmallRects = [];
  }

  function handleBinaryPacket(buf) {
    const t0 = performance.now();
    byteCounter += buf.byteLength;
    if (buf.byteLength < 24) return;
    const dv = new DataView(buf);
    if (dv.getUint16(0, true) !== 0x4d4f) return;

    const flags = dv.getUint8(3);
    const tileCount = dv.getUint16(6, true);
    const fw = dv.getUint16(8, true);
    const fh = dv.getUint16(10, true);
    const pktSeq = dv.getUint32(12, true);
    ensureCanvasSize(fw, fh);

    let u8, bdv, p;
    if ((flags & 0x02) !== 0) {
      if (buf.byteLength < 28) return;
      const uncompLen = dv.getUint32(24, true);
      if (!wholeLz4Buf || wholeLz4Buf.length < uncompLen + 256) {
        wholeLz4Buf = new Uint8Array(uncompLen + 4096);
      }
      const n = lz4DecompressBlock(new Uint8Array(buf, 28), wholeLz4Buf);
      u8 = wholeLz4Buf.subarray(0, n);
      bdv = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
      p = 0;
    } else {
      u8 = new Uint8Array(buf);
      bdv = dv;
      p = 24;
    }

    for (let i = 0; i < tileCount; i++) {
      if (p + 12 > u8.length) break;
      const tx = bdv.getUint16(p, true);
      const ty = bdv.getUint16(p + 2, true);
      const tw = bdv.getUint16(p + 4, true);
      const th = bdv.getUint16(p + 6, true);
      const mode = bdv.getUint8(p + 8);
      const compLen = bdv.getUint16(p + 10, true);
      p += 12;
      if (p + compLen > u8.length) break;
      const slice = u8.subarray(p, p + compLen);
      p += compLen;

      if (mode === 4 && compLen >= 3) {
        const packed = (0xff000000 | (slice[2] << 16) | (slice[1] << 8) | slice[0]) >>> 0;
        for (let dy = 0; dy < th; dy++) {
          const rOff = (ty + dy) * fw + tx;
          imgU32.fill(packed, rOff, rOff + tw);
        }
      } else if (mode === 1) {
        decodeQoiRect(slice, compLen, imgU32, fw, tx, ty, tw, th);
      } else if (mode === 3) {
        const qLen = lz4DecompressBlock(slice, lz4Scratch);
        decodeQoiRect(lz4Scratch, qLen, imgU32, fw, tx, ty, tw, th);
      } else if (mode === 2) {
        const hw = tw >> 1, hh = th >> 1;
        decodeQoiRect(slice, compLen, sub32, hw, 0, 0, hw, hh);
        for (let sy = 0; sy < hh; sy++) {
          const r0 = (ty + sy * 2) * fw + tx;
          const r1 = r0 + fw;
          for (let sx = 0; sx < hw; sx++) {
            const c = sub32[sy * hw + sx];
            imgU32[r0 + sx * 2] = c; imgU32[r0 + sx * 2 + 1] = c;
            imgU32[r1 + sx * 2] = c; imgU32[r1 + sx * 2 + 1] = c;
          }
        }
      }

      if (!dirtyBBox) {
        dirtyBBox = [tx, ty, tx + tw, ty + th];
      } else {
        if (tx < dirtyBBox[0]) dirtyBBox[0] = tx;
        if (ty < dirtyBBox[1]) dirtyBBox[1] = ty;
        if (tx + tw > dirtyBBox[2]) dirtyBBox[2] = tx + tw;
        if (ty + th > dirtyBBox[3]) dirtyBBox[3] = ty + th;
      }
      if (dirtySmallRects !== null) {
        if (dirtySmallRects.length < 20 && tileCount <= 20) {
          dirtySmallRects.push([tx, ty, tw, th]);
        } else {
          dirtySmallRects = null;
        }
      }
    }

    frameCounter++;
    lastDecMs = performance.now() - t0;

    if (ws && ws.readyState === 1) {
      ackDv.setUint8(0, 8);
      ackDv.setUint32(1, pktSeq, true);
      ackDv.setUint16(5, Math.min(65535, Math.round(lastDecMs * 1000)), true);
      ws.send(ackBuf);
    }

    if (!rafPresentId) {
      rafPresentId = requestAnimationFrame(presentPendingCanvas);
    }
  }

  // Anti-Stuck Input Tracking
  const inputBuf = new ArrayBuffer(16);
  const inputDv = new DataView(inputBuf);
  let moveRafId = 0;
  let moveDirty = false;
  let heldButtonsMask = 0;
  const heldKeys = new Map();

  function releaseAllInputs() {
    if (ws && ws.readyState === 1) {
      for (let btn = 1; btn <= 3; btn++) {
        if (heldButtonsMask & (1 << btn)) {
          inputDv.setUint8(0, 2);
          inputDv.setUint8(1, btn);
          inputDv.setUint8(2, 0);
          ws.send(inputBuf);
        }
      }
      for (const [k, code] of heldKeys.entries()) {
        ws.send(JSON.stringify({ type: 'key', key: k, code, pressed: false }));
      }
    }
    heldButtonsMask = 0;
    heldKeys.clear();
  }

  window.addEventListener('blur', releaseAllInputs);

  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      releaseAllInputs();
    } else if (isAuthenticated) {
      presentPendingCanvas();
      if (ws && ws.readyState === 1) {
        inputDv.setUint8(0, 7);
        ws.send(inputBuf);
      } else if (!ws || ws.readyState > 1) {
        connectStream(currentMon);
      }
    }
  });

  function renderHudMonitors() {
    const wrap = document.getElementById('hud-monitors');
    if (wrap.children.length === monitors.length && monitors.length > 0) {
      monitors.forEach(({ monitor: m }, idx) => {
        const btn = wrap.children[idx];
        if (btn) btn.classList.toggle('active', m.id === currentMon);
      });
      return;
    }
    wrap.innerHTML = '';
    for (const { monitor: m } of monitors) {
      const btn = document.createElement('button');
      btn.className = 'mbtn' + (m.id === currentMon ? ' active' : '');
      btn.dataset.monId = String(m.id);
      btn.innerHTML = `<span class="m-full">${m.name}</span><span class="m-short">${m.id + 1}</span>`;
      btn.title = `${m.name} (${m.width}×${m.height})`;
      btn.onclick = () => connectStream(m.id);
      wrap.appendChild(btn);
    }
  }

  function connectStream(monId) {
    releaseAllInputs();
    if (reconnectTimer) { clearTimeout(reconnectTimer); reconnectTimer = null; }
    currentMon = monId;
    renderHudMonitors();
    renderDisplayPane();
    const topbarEl = document.getElementById('topbar');
    topbarEl.classList.add('offline');

    if (ws) {
      const old = ws;
      ws = null;
      try { old.close(); } catch (_) {}
    }

    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const qMode = qualityTier === 2 ? 'lossless' : (qualityTier === 3 ? 'lowbw' : 'adaptive');
    const sock = new WebSocket(`${proto}//${location.host}/ws/stream/${monId}?quality=${qMode}`);
    sock.binaryType = 'arraybuffer';
    ws = sock;

    sock.onopen = () => {
      if (ws !== sock) return;
      reconnectDelay = 700;
      topbarEl.classList.remove('offline');
    };
    sock.onclose = () => {
      if (ws !== sock) return;
      topbarEl.classList.add('offline');
      if (isAuthenticated) {
        reconnectTimer = setTimeout(() => connectStream(currentMon), reconnectDelay);
        reconnectDelay = Math.min(2500, Math.round(reconnectDelay * 1.4));
      }
    };
    sock.onmessage = (ev) => {
      if (ev.data instanceof ArrayBuffer) {
        handleBinaryPacket(ev.data);
      } else if (typeof ev.data === 'string') {
        try {
          const msg = JSON.parse(ev.data);
          if (msg.event === 'ime_status' && msg.ime) applyImeState(msg.ime);
          else if (msg.event === 'stream_telemetry') serverRttMs = msg.rtt_ms || 0;
        } catch (_) {}
      }
    };
    const mInfo = monitors.find(x => x.monitor.id === monId);
    document.title = mInfo ? `OmniDesk · ${mInfo.monitor.name}` : 'OmniDesk';
  }

  function flushPendingMove() {
    if (moveRafId) { cancelAnimationFrame(moveRafId); moveRafId = 0; }
    if (!moveDirty) return;
    moveDirty = false;
    if (!ws || ws.readyState !== 1) return;
    inputDv.setUint8(0, 1);
    inputDv.setUint16(2, currentMon, true);
    inputDv.setInt32(4, vcurX, true);
    inputDv.setInt32(8, vcurY, true);
    ws.send(inputBuf);
  }

  function sendMove(x, y) {
    vcurX = Math.max(0, Math.min(canvas.width - 1, Math.round(x)));
    vcurY = Math.max(0, Math.min(canvas.height - 1, Math.round(y)));
    updateVirtualCursorDom();
    moveDirty = true;
    if (!moveRafId) moveRafId = requestAnimationFrame(flushPendingMove);
  }

  function sendButton(btn, pressed) {
    flushPendingMove();
    if (pressed) heldButtonsMask |= (1 << btn);
    else heldButtonsMask &= ~(1 << btn);
    if (!ws || ws.readyState !== 1) return;
    inputDv.setUint8(0, 2);
    inputDv.setUint8(1, btn);
    inputDv.setUint8(2, pressed ? 1 : 0);
    ws.send(inputBuf);
  }

  function sendScrollTicks(dx, dy) {
    if ((dx === 0 && dy === 0) || !ws || ws.readyState !== 1) return;
    inputDv.setUint8(0, 3);
    inputDv.setInt16(2, Math.max(-5, Math.min(5, dx)), true);
    inputDv.setInt16(4, Math.max(-5, Math.min(5, dy)), true);
    ws.send(inputBuf);
  }

  function clientToCanvas(clientX, clientY) {
    const r = canvas.getBoundingClientRect();
    const scaleX = canvas.width / Math.max(1, r.width);
    const scaleY = canvas.height / Math.max(1, r.height);
    return [
      Math.max(0, Math.min(canvas.width - 1, Math.round((clientX - r.left) * scaleX))),
      Math.max(0, Math.min(canvas.height - 1, Math.round((clientY - r.top) * scaleY)))
    ];
  }

  // Desktop Pointer Events with Pointer Capture (prevents stuck drags outside canvas!)
  canvas.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'touch') return;
    canvas.focus();
    e.preventDefault();
    try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
    const [x, y] = clientToCanvas(e.clientX, e.clientY);
    sendMove(x, y);
    const btn = e.button === 2 ? 2 : (e.button === 1 ? 3 : 1);
    sendButton(btn, true);
  });

  canvas.addEventListener('pointermove', (e) => {
    if (e.pointerType === 'touch') return;
    const [x, y] = clientToCanvas(e.clientX, e.clientY);
    sendMove(x, y);
  });

  function handleMousePointerEnd(e) {
    if (e.pointerType === 'touch') return;
    e.preventDefault();
    try { canvas.releasePointerCapture(e.pointerId); } catch (_) {}
    const btn = e.button === 2 ? 2 : (e.button === 1 ? 3 : 1);
    sendButton(btn, false);
  }
  canvas.addEventListener('pointerup', handleMousePointerEnd);
  canvas.addEventListener('pointercancel', handleMousePointerEnd);
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());

  // Sub-Pixel Smooth Trackpad & Mouse Wheel Accumulator
  let wheelAccumX = 0;
  let wheelAccumY = 0;
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const mult = e.deltaMode === 1 ? 32 : (e.deltaMode === 2 ? 320 : 1);
    wheelAccumX += e.deltaX * mult;
    wheelAccumY += e.deltaY * mult;
    const STEP = 36;
    const tx = Math.trunc(wheelAccumX / STEP);
    const ty = Math.trunc(wheelAccumY / STEP);
    if (tx !== 0 || ty !== 0) {
      wheelAccumX -= tx * STEP;
      wheelAccumY -= ty * STEP;
      // Positive wheelAccumY = scroll down => X11 negative dy; positive wheelAccumX = scroll right => positive dx
      sendScrollTicks(tx, -ty);
    }
  }, { passive: false });

  // Mobile Touch Engine (Direct Touch + Ballistic Virtual Trackpad + Pinch Zoom + 2-Finger Scroll)
  let touchStartTs = 0, lastTouchX = 0, lastTouchY = 0, totalTravel = 0;
  let longPressTimer = null, pinchStartDist = 0, pinchStartScale = 1.0;
  let twoFingerLastY = 0, twoFingerLastCenter = null;

  canvas.addEventListener('touchstart', (e) => {
    e.preventDefault();
    if (longPressTimer) { clearTimeout(longPressTimer); longPressTimer = null; }
    if (e.touches.length === 1) {
      const t = e.touches[0];
      touchStartTs = performance.now();
      lastTouchX = t.clientX;
      lastTouchY = t.clientY;
      totalTravel = 0;
      if (!trackpadMode) {
        const [cx, cy] = clientToCanvas(t.clientX, t.clientY);
        sendMove(cx, cy);
      }
      longPressTimer = setTimeout(() => {
        if (totalTravel < 12) { sendButton(2, true); sendButton(2, false); }
      }, 520);
    } else if (e.touches.length === 2) {
      totalTravel = 999;
      pinchStartDist = Math.hypot(
        e.touches[0].clientX - e.touches[1].clientX,
        e.touches[0].clientY - e.touches[1].clientY
      );
      pinchStartScale = zoomScale;
      twoFingerLastY = (e.touches[0].clientY + e.touches[1].clientY) * 0.5;
      twoFingerLastCenter = [
        (e.touches[0].clientX + e.touches[1].clientX) * 0.5,
        twoFingerLastY
      ];
    }
  }, { passive: false });

  canvas.addEventListener('touchmove', (e) => {
    e.preventDefault();
    if (e.touches.length === 1) {
      const t = e.touches[0];
      const dx = t.clientX - lastTouchX;
      const dy = t.clientY - lastTouchY;
      lastTouchX = t.clientX;
      lastTouchY = t.clientY;
      totalTravel += Math.hypot(dx, dy);
      if (totalTravel > 10 && longPressTimer) {
        clearTimeout(longPressTimer);
        longPressTimer = null;
      }
      if (trackpadMode) {
        const gain = Math.min(4.8, 1.8 + Math.hypot(dx, dy) * 0.08);
        sendMove(vcurX + dx * gain, vcurY + dy * gain);
      } else {
        const [cx, cy] = clientToCanvas(t.clientX, t.clientY);
        sendMove(cx, cy);
      }
    } else if (e.touches.length === 2) {
      const dist = Math.hypot(
        e.touches[0].clientX - e.touches[1].clientX,
        e.touches[0].clientY - e.touches[1].clientY
      );
      const midX = (e.touches[0].clientX + e.touches[1].clientX) * 0.5;
      const midY = (e.touches[0].clientY + e.touches[1].clientY) * 0.5;
      if (pinchStartDist > 20 && Math.abs(dist - pinchStartDist) > 16) {
        zoomScale = Math.max(1.0, Math.min(4.0, pinchStartScale * (dist / pinchStartDist)));
        if (twoFingerLastCenter) {
          panX += midX - twoFingerLastCenter[0];
          panY += midY - twoFingerLastCenter[1];
        }
        applyZoomTransform();
      } else if (Math.abs(midY - twoFingerLastY) > 22) {
        sendScrollTicks(0, midY > twoFingerLastY ? 1 : -1);
        twoFingerLastY = midY;
      }
      twoFingerLastCenter = [midX, midY];
    }
  }, { passive: false });

  canvas.addEventListener('touchend', (e) => {
    e.preventDefault();
    if (longPressTimer) { clearTimeout(longPressTimer); longPressTimer = null; }
    if (totalTravel < 12 && (performance.now() - touchStartTs) < 280 && e.changedTouches.length === 1) {
      if (!trackpadMode) {
        const t = e.changedTouches[0];
        const [cx, cy] = clientToCanvas(t.clientX, t.clientY);
        sendMove(cx, cy);
      }
      sendButton(1, true);
      sendButton(1, false);
    }
  }, { passive: false });

  // Keyboard & Conflict-Free Remote IME Hotkeys (⌥Space & Double-Shift)
  function sendKeyTap(keyName, code = 0) {
    if (!ws || ws.readyState !== 1) return;
    ws.send(JSON.stringify({ type: 'key', key: keyName, code, pressed: true }));
    ws.send(JSON.stringify({ type: 'key', key: keyName, code, pressed: false }));
  }

  let shiftSoloCandidate = false;
  let lastShiftUpTs = 0;

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      const qdp = document.getElementById('qd-picker');
      if (qdp && qdp.classList.contains('open')) {
        e.preventDefault();
        qdp.classList.remove('open');
        document.getElementById('qd-edit').classList.remove('active');
        canvas.focus();
        return;
      }
      const wm = document.getElementById('win-modal');
      if (wm && wm.classList.contains('open')) {
        e.preventDefault();
        wm.classList.remove('open');
        canvas.focus();
        return;
      }
      const cp = document.getElementById('clip-modal');
      if (cp.classList.contains('open')) {
        e.preventDefault();
        cp.classList.remove('open');
        canvas.focus();
        return;
      }
    }
    const tag = (document.activeElement && document.activeElement.tagName) || '';
    const inField = (tag === 'INPUT' || tag === 'TEXTAREA') && document.activeElement.id !== 'mobile-ime';

    if (!inField && e.altKey && !e.metaKey && !e.ctrlKey && e.code === 'KeyW') {
      e.preventDefault();
      e.stopPropagation();
      toggleWindowManager();
      return;
    }
    if (!inField && e.altKey && !e.metaKey && !e.ctrlKey && e.code === 'Space') {
      e.preventDefault();
      e.stopPropagation();
      shiftSoloCandidate = false;
      toggleRemoteIme();
      return;
    }
    if (!inField) {
      if (e.key === 'Shift' && !e.repeat && !e.metaKey && !e.ctrlKey && !e.altKey) {
        shiftSoloCandidate = true;
      } else if (e.key !== 'Shift') {
        shiftSoloCandidate = false;
      }
    }
  }, true);

  window.addEventListener('keyup', (e) => {
    const tag = (document.activeElement && document.activeElement.tagName) || '';
    const inField = (tag === 'INPUT' || tag === 'TEXTAREA') && document.activeElement.id !== 'mobile-ime';
    if (!inField && e.key === 'Shift' && shiftSoloCandidate) {
      shiftSoloCandidate = false;
      const now = performance.now();
      if (now - lastShiftUpTs <= 300) {
        lastShiftUpTs = 0;
        toggleRemoteIme();
      } else {
        lastShiftUpTs = now;
      }
    }
  }, true);

  canvas.addEventListener('keydown', (e) => {
    if (!ws || ws.readyState !== 1) return;
    if (e.altKey && !e.metaKey && !e.ctrlKey && e.code === 'Space') {
      e.preventDefault();
      return;
    }
    e.preventDefault();
    const code = e.keyCode || 0;
    heldKeys.set(e.key, code);
    ws.send(JSON.stringify({ type: 'key', key: e.key, code, pressed: true }));
  });

  canvas.addEventListener('keyup', (e) => {
    if (!ws || ws.readyState !== 1) return;
    e.preventDefault();
    const code = e.keyCode || 0;
    heldKeys.delete(e.key);
    ws.send(JSON.stringify({ type: 'key', key: e.key, code, pressed: false }));
  });

  // Mobile Soft Keyboard Bridge
  const ime = document.getElementById('mobile-ime');
  const keyStrip = document.getElementById('key-strip');
  let imeComposing = false;
  function setKeyStripOpen(open) {
    keyStrip.classList.toggle('open', open);
    document.getElementById('btn-kbd').classList.toggle('active', open);
    if (open) { ime.value = ''; ime.focus(); }
    else { ime.blur(); }
  }
  document.getElementById('btn-kbd').onclick = () => setKeyStripOpen(!keyStrip.classList.contains('open'));
  ime.addEventListener('compositionstart', () => { imeComposing = true; });
  ime.addEventListener('compositionend', (e) => {
    imeComposing = false;
    const text = ime.value || e.data || '';
    if (text && ws && ws.readyState === 1) ws.send(JSON.stringify({ type: 'text', text }));
    ime.value = '';
  });
  ime.addEventListener('input', (e) => {
    if (imeComposing || e.isComposing) return;
    if (ime.value && ws && ws.readyState === 1) {
      ws.send(JSON.stringify({ type: 'text', text: ime.value }));
      ime.value = '';
    }
  });
  ime.addEventListener('keydown', (e) => {
    if (['Backspace', 'Enter', 'Escape', 'Tab'].includes(e.key)) {
      e.preventDefault();
      sendKeyTap(e.key, e.keyCode || 0);
    }
  });
  for (const chip of document.querySelectorAll('.kchip')) {
    chip.onclick = () => { sendKeyTap(chip.dataset.key); ime.focus(); };
  }

  // Mobile Touch Controls
  function toggleTouchTrackpadMode() {
    trackpadMode = !trackpadMode;
    const mobBtn = document.getElementById('btn-touch-mode');
    if (mobBtn) {
      mobBtn.textContent = trackpadMode ? '触控板' : '直触';
      mobBtn.classList.toggle('active', !trackpadMode);
    }
    updateVirtualCursorDom();
    renderQuickDock();
    showToast(trackpadMode ? '已切至虚拟触控板模式' : '已切至直触点击模式');
  }
  document.getElementById('btn-touch-mode').onclick = toggleTouchTrackpadMode;
  document.getElementById('btn-rclick').onclick = () => { sendButton(2, true); sendButton(2, false); };
  document.getElementById('btn-zoom').onclick = () => {
    zoomScale = zoomScale < 1.5 ? 1.8 : (zoomScale < 2.4 ? 2.8 : 1.0);
    panX = 0; panY = 0;
    applyZoomTransform();
  };

  // Remote IME Toggle (Synced across Floating Quick-Dock & Mobile Bar)
  let currentImeLang = 'en';
  let pluginEnabledMap = {};

  function applyImeState(snap) {
    if (!snap) return;
    currentImeLang = snap.lang === 'zh' ? 'zh' : 'en';
    const label = currentImeLang === 'zh' ? '中' : 'EN';
    const mobBtn = document.getElementById('btn-ime-mob');
    if (mobBtn) {
      mobBtn.textContent = label;
      mobBtn.classList.toggle('active', currentImeLang === 'zh');
      mobBtn.style.display = snap.plugin_enabled === false ? 'none' : '';
    }
    renderQuickDock();
  }

  async function refreshImeStatus() {
    try {
      const snap = await fetch('/api/ime/status').then(r => r.json());
      applyImeState(snap);
    } catch (_) {}
  }

  async function toggleRemoteIme() {
    applyImeState({ lang: currentImeLang === 'zh' ? 'en' : 'zh', plugin_enabled: true });
    if (ws && ws.readyState === 1) {
      ws.send(new Uint8Array([10, 0]));
      return;
    }
    const res = await fetch('/api/ime/switch', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ mode: 'toggle' })
    }).then(r => r.json());
    if (res.ime) applyImeState(res.ime);
  }
  document.getElementById('btn-ime-mob').onclick = toggleRemoteIme;

  // Cross-Monitor Drag-and-Drop Window Manager
  const winModal = document.getElementById('win-modal');
  const wmGrid = document.getElementById('wm-grid');
  const wmFilter = document.getElementById('wm-filter');
  const btnWmCage = document.getElementById('btn-wm-cage');
  const wmCageLabel = document.getElementById('wm-cage-label');
  let wmState = { monitors: [], windows: [], cage_enabled: false, active_remote_monitor: null };
  let wmDragWinId = null;

  function updateWmCageUi() {
    const on = !!pluginEnabledMap['window.remote_screen_cage'];
    btnWmCage.classList.toggle('on', on);
    wmCageLabel.textContent = on ? '弹窗锁定当前屏：开' : '弹窗锁定当前屏：关';
  }

  function escapeHtml(s) {
    return String(s || '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }

  function renderWindowManager() {
    updateWmCageUi();
    const q = (wmFilter.value || '').trim().toLowerCase();
    const mons = [...(wmState.monitors || [])].sort((a, b) => (a.y - b.y) || (a.x - b.x));
    const wins = (wmState.windows || []).filter((w) => {
      if (!q) return true;
      return (w.title || '').toLowerCase().includes(q) || (w.app_class || '').toLowerCase().includes(q);
    });

    wmGrid.innerHTML = '';
    for (const mon of mons) {
      const isCur = mon.id === currentMon;
      const monWins = wins.filter((w) => w.monitor_id === mon.id);

      const card = document.createElement('div');
      card.className = 'wm-mon' + (isCur ? ' current' : '');
      card.dataset.monId = String(mon.id);

      card.addEventListener('dragover', (e) => {
        e.preventDefault();
        card.classList.add('drag-over');
      });
      card.addEventListener('dragleave', () => card.classList.remove('drag-over'));
      card.addEventListener('drop', async (e) => {
        e.preventDefault();
        card.classList.remove('drag-over');
        const raw = e.dataTransfer.getData('text/plain');
        const wid = parseInt(raw || String(wmDragWinId || ''), 10);
        wmDragWinId = null;
        if (!Number.isFinite(wid)) return;
        await moveRemoteWindow(wid, mon.id, mon.name);
      });

      const head = document.createElement('div');
      head.className = 'wm-mon-head';
      head.innerHTML = `
        <span class="wm-mon-name" title="点击切换到此显示器查看">
          <span>${escapeHtml(mon.name)}</span>
          ${isCur ? '<span class="wm-badge">当前查看</span>' : ''}
        </span>
        <span class="wm-mon-meta">${mon.width}×${mon.height} · ${monWins.length} 窗</span>
      `;
      head.querySelector('.wm-mon-name').onclick = () => {
        if (mon.id !== currentMon) connectStream(mon.id);
        winModal.classList.remove('open');
        canvas.focus();
      };
      card.appendChild(head);

      const list = document.createElement('div');
      list.className = 'wm-list';
      if (!monWins.length) {
        const empty = document.createElement('div');
        empty.className = 'wm-empty';
        empty.textContent = '拖拽窗口到此处移动';
        list.appendChild(empty);
      } else {
        for (const w of monWins) {
          const row = document.createElement('div');
          row.className = 'wm-win' + (w.is_active ? ' active' : '');
          row.draggable = true;
          row.addEventListener('dragstart', (e) => {
            wmDragWinId = w.id;
            row.classList.add('dragging');
            try { e.dataTransfer.setData('text/plain', String(w.id)); } catch (_) {}
            e.dataTransfer.effectAllowed = 'move';
          });
          row.addEventListener('dragend', () => {
            row.classList.remove('dragging');
            wmDragWinId = null;
          });

          const initial = ((w.app_class || w.title || '?').trim()[0] || '?').toUpperCase();
          const tags = [];
          if (w.app_class) tags.push(w.app_class);
          if (w.is_dialog) tags.push('弹窗');
          if (w.is_maximized) tags.push('最大化');
          if (w.is_minimized) tags.push('最小化');
          tags.push(`${w.width}×${w.height}`);

          row.innerHTML = `
            <div class="wm-win-left">
              <span class="wm-app-dot">${escapeHtml(initial)}</span>
              <div class="wm-win-info">
                <span class="wm-win-title" title="${escapeHtml(w.title)}">${escapeHtml(w.title)}</span>
                <span class="wm-win-sub">${escapeHtml(tags.join(' · '))}</span>
              </div>
            </div>
            <div class="wm-win-ops">
              ${!isCur ? '<button class="wm-op pull" data-act="pull" title="一键拉到当前远程屏幕">拉到此屏</button>' : ''}
              <button class="wm-op" data-act="focus" title="置顶聚焦">聚焦</button>
              <button class="wm-op danger" data-act="close" title="关闭窗口">×</button>
            </div>
          `;

          const pullBtn = row.querySelector('[data-act="pull"]');
          if (pullBtn) {
            pullBtn.onclick = (ev) => {
              ev.stopPropagation();
              const curMonObj = (wmState.monitors || []).find((m) => m.id === currentMon);
              moveRemoteWindow(w.id, currentMon, curMonObj ? curMonObj.name : `#${currentMon}`);
            };
          }
          row.querySelector('[data-act="focus"]').onclick = async (ev) => {
            ev.stopPropagation();
            const r = await fetch('/api/windows/activate', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ window_id: w.id })
            }).then(x => x.json());
            if (r.ok) {
              if (w.monitor_id !== currentMon) connectStream(w.monitor_id);
              showToast(`已聚焦：${w.title.slice(0, 22)}`);
              winModal.classList.remove('open');
              canvas.focus();
            } else {
              showToast(r.error || '聚焦失败');
            }
          };
          row.querySelector('[data-act="close"]').onclick = async (ev) => {
            ev.stopPropagation();
            const r = await fetch('/api/windows/close', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ window_id: w.id })
            }).then(x => x.json());
            if (r.ok) {
              showToast('已发送关闭请求');
              setTimeout(refreshWindowManager, 180);
            } else {
              showToast(r.error || '关闭失败');
            }
          };

          list.appendChild(row);
        }
      }
      card.appendChild(list);
      wmGrid.appendChild(card);
    }
  }

  async function refreshWindowManager() {
    try {
      const r = await fetch('/api/windows').then(x => x.json());
      if (r && r.ok) {
        wmState = r;
        pluginEnabledMap['window.remote_screen_cage'] = !!r.cage_enabled;
        renderQuickDock();
        renderWindowManager();
      } else if (r && r.error) {
        showToast(r.error);
      }
    } catch (_) {}
  }

  async function moveRemoteWindow(winId, targetMonId, targetName) {
    const r = await fetch('/api/windows/move', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ window_id: winId, monitor_id: targetMonId, activate: true })
    }).then(x => x.json());
    if (r && r.ok) {
      showToast(`已移至 ${targetName}`);
      setTimeout(refreshWindowManager, 140);
    } else {
      showToast((r && r.error) || '移动失败');
    }
  }

  function openWindowManager() {
    winModal.classList.add('open');
    refreshWindowManager();
  }

  function toggleWindowManager() {
    if (winModal.classList.contains('open')) {
      winModal.classList.remove('open');
      canvas.focus();
    } else {
      openWindowManager();
    }
  }

  document.getElementById('btn-win-mgr').onclick = openWindowManager;
  winModal.onclick = () => { winModal.classList.remove('open'); canvas.focus(); };
  document.getElementById('btn-wm-close').onclick = () => { winModal.classList.remove('open'); canvas.focus(); };
  document.getElementById('btn-wm-refresh').onclick = refreshWindowManager;
  wmFilter.oninput = renderWindowManager;
  btnWmCage.onclick = async () => {
    await togglePluginById(
      'window.remote_screen_cage',
      '已开启：新弹窗将自动锁定在当前查看的屏幕',
      '已关闭弹窗锁定当前屏'
    );
    updateWmCageUi();
  };

  // Clipboard Modal
  const clipModal = document.getElementById('clip-modal');
  const clipArea = document.getElementById('clip-textarea');

  async function pullClipboard(notify = false) {
    try {
      const r = await fetch('/api/clipboard').then(x => x.json());
      if (r.ok) {
        clipArea.value = r.text || '';
        if (notify) showToast('已读取远端剪贴板');
      } else if (notify) showToast(r.error || '读取失败');
    } catch (_) {}
  }

  function openClipboard() {
    clipModal.classList.add('open');
    pullClipboard(false);
    setTimeout(() => clipArea.focus(), 30);
  }
  document.getElementById('btn-clip-mob').onclick = openClipboard;
  clipModal.onclick = () => clipModal.classList.remove('open');
  document.getElementById('btn-clip-pull').onclick = () => pullClipboard(true);
  document.getElementById('btn-clip-copy').onclick = async () => {
    try { await navigator.clipboard.writeText(clipArea.value || ''); }
    catch (_) { clipArea.select(); document.execCommand('copy'); }
    showToast('已复制');
  };
  document.getElementById('btn-clip-push').onclick = async () => {
    const r = await fetch('/api/clipboard', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ text: clipArea.value, type_into_focus: false })
    }).then(x => x.json());
    if (r.ok) { showToast('已写入远端剪贴板'); clipModal.classList.remove('open'); }
    else showToast(r.error || '写入失败');
  };
  document.getElementById('btn-clip-type').onclick = async () => {
    const r = await fetch('/api/clipboard', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ text: clipArea.value, type_into_focus: true })
    }).then(x => x.json());
    if (r.ok) { showToast('已直接输入远端窗口'); clipModal.classList.remove('open'); }
    else showToast(r.error || '输入失败');
  };

  // Top Bar & Side Panel Controls
  function setPanelOpen(open) {
    if (open && keyStrip.classList.contains('open')) setKeyStripOpen(false);
    document.body.classList.toggle('panel-open', open);
    document.getElementById('btn-panel').classList.toggle('active', open);
    if (open) {
      thumbEpoch = Date.now();
      setTimeout(renderDisplayPane, 40);
    }
  }
  document.getElementById('btn-panel').onclick = () => setPanelOpen(!document.body.classList.contains('panel-open'));
  document.getElementById('btn-close-panel').onclick = () => setPanelOpen(false);
  document.getElementById('backdrop').onclick = () => setPanelOpen(false);

  document.getElementById('btn-zen').onclick = () => document.body.classList.add('zen');
  document.getElementById('zen-pill').onclick = () => document.body.classList.remove('zen');
  document.getElementById('btn-fs').onclick = () => {
    if (!document.fullscreenElement) document.documentElement.requestFullscreen();
    else document.exitFullscreen();
  };

  for (const b of document.querySelectorAll('.tab-btn')) {
    b.onclick = () => {
      for (const x of document.querySelectorAll('.tab-btn')) x.classList.toggle('active', x === b);
      for (const p of document.querySelectorAll('.pane')) p.classList.toggle('active', p.id === b.dataset.tab);
      if (b.dataset.tab === 'p-display') { thumbEpoch = Date.now(); setTimeout(renderDisplayPane, 20); }
      if (b.dataset.tab === 'p-access') refreshSecurity();
      if (b.dataset.tab === 'p-system') refreshPlugins();
    };
  }

  // Quality & FPS Segmented Controls
  for (const b of document.querySelectorAll('#seg-quality button')) {
    b.onclick = () => {
      qualityTier = parseInt(b.dataset.q, 10);
      for (const x of document.querySelectorAll('#seg-quality button')) x.classList.toggle('active', x === b);
      if (ws && ws.readyState === 1) ws.send(new Uint8Array([9, qualityTier]));
      else connectStream(currentMon);
    };
  }
  for (const b of document.querySelectorAll('#seg-fps button')) {
    b.onclick = async () => {
      const fps = parseInt(b.dataset.fps, 10);
      for (const x of document.querySelectorAll('#seg-fps button')) x.classList.toggle('active', x === b);
      await fetch('/api/stream/settings', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ fps })
      });
    };
  }

  async function refreshTopology() {
    const [stRes, monRes] = await Promise.all([
      fetch('/api/status').then(r => r.json()),
      fetch('/api/monitors').then(r => r.json())
    ]);
    document.getElementById('dx-state').textContent = stRes.dx_mouse_ready ? 'dx-mouse 就绪' : '仅 VLM';
    monitors = monRes.monitors || [];
    if (!monitors.some(x => x.monitor.id === currentMon) && monitors.length > 0) {
      currentMon = monitors[0].monitor.id;
    }
    renderHudMonitors();
    renderDisplayPane();
  }

  function renderDisplayPane() {
    const box = document.getElementById('minimap');
    const list = document.getElementById('mon-list');
    box.innerHTML = '';
    list.innerHTML = '';
    if (!monitors.length) return;

    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const { monitor: m } of monitors) {
      minX = Math.min(minX, m.x); minY = Math.min(minY, m.y);
      maxX = Math.max(maxX, m.x + m.width); maxY = Math.max(maxY, m.y + m.height);
    }
    const spanW = Math.max(1, maxX - minX);
    const spanH = Math.max(1, maxY - minY);
    const pad = 10;
    const availW = (box.clientWidth || 286) - pad * 2;
    const availH = (box.clientHeight || 156) - pad * 2;
    const scale = Math.min(availW / spanW, availH / spanH);
    const offsetX = pad + (availW - spanW * scale) * 0.5;
    const offsetY = pad + (availH - spanH * scale) * 0.5;

    for (const { monitor: m } of monitors) {
      const node = document.createElement('div');
      node.className = 'mnode' + (m.id === currentMon ? ' active' : '');
      node.style.left = `${offsetX + (m.x - minX) * scale}px`;
      node.style.top = `${offsetY + (m.y - minY) * scale}px`;
      node.style.width = `${Math.max(40, m.width * scale - 3)}px`;
      node.style.height = `${Math.max(26, m.height * scale - 3)}px`;
      node.style.backgroundImage = `url("/api/monitors/${m.id}/thumb?t=${thumbEpoch}")`;
      node.innerHTML = `<div class="mnode-name">${m.name}</div><div class="mnode-res">${m.width}×${m.height}</div>`;
      node.onclick = () => connectStream(m.id);
      box.appendChild(node);

      const row = document.createElement('div');
      row.className = 'row';
      row.style.cursor = 'pointer';
      row.style.padding = '3px 0';
      row.style.color = m.id === currentMon ? 'var(--fg)' : 'var(--fg-2)';
      row.innerHTML = `<span style="font-weight:${m.id === currentMon ? '600' : '400'};">${m.name}${m.is_primary ? ' (主屏)' : ''}</span><span class="sub" style="font-variant-numeric:tabular-nums;">${m.width}×${m.height}</span>`;
      row.onclick = () => {
        connectStream(m.id);
        if (window.innerWidth <= 900) setPanelOpen(false);
      };
      list.appendChild(row);
    }
  }

  // Refresh live thumbnails quietly only while Display panel is open
  setInterval(() => {
    if (!document.hidden && document.body.classList.contains('panel-open')) {
      const pane = document.getElementById('p-display');
      if (pane && pane.classList.contains('active')) {
        thumbEpoch = Date.now();
        for (const node of document.querySelectorAll('#minimap .mnode')) {
          const m = (node.style.backgroundImage || '').match(/\/api\/monitors\/(\d+)\/thumb/);
          if (m) node.style.backgroundImage = `url("/api/monitors/${m[1]}/thumb?t=${thumbEpoch}")`;
        }
      }
    }
  }, 5000);

  const PLUGIN_LABELS = {
    'display.eco_idle_vrr': '智能静默降频',
    'transfer.file_drop_portal': '拖拽传文件',
    'power.anti_sleep_keepalive': '防休眠保活',
    'input.system_chord_guard': '系统组合键直发',
    'capture.lossless_snapshot': '原画无损截屏',
    'privacy.physical_curtain': '物理防窥暗屏',
    'window.remote_screen_cage': '弹窗锁定当前屏',
    'input.macos_ime_switcher': '跨端中英切换',
    'input.clipboard_bridge': '双向剪贴板',
    'wasm.cursor_foveated_roi': '光标焦点无损',
    'wasm.user.center_code_roi': '中心代码增强',
    'wasm.user.edge_spotlight': '底栏无损增强',
    'wasm.user.opt_top_corner_redact': '右上通知打码',
    'wasm.privacy_shield': '隐私区域打码',
    'wasm.cross_os_keymapper': 'Cmd 映射 Ctrl',
    'core.cursor_compositor': '硬件光标合成',
    'ai.visual_activity_digest': '屏幕焦点感知',
    'ai.shm_seqlock_tap': '共享内存帧环',
    'codec.simd_adaptive_qoi_lz4': '脏块无损编码',
    'security.trusted_ip_2fa': 'IP 门禁与 2FA'
  };

  function shortPluginLabel(p) {
    if (PLUGIN_LABELS[p.id]) return PLUGIN_LABELS[p.id];
    if (p.id.startsWith('capture.')) return '原生零拷贝采集';
    if (p.id.startsWith('vdisplay.')) return '虚拟显示器';
    if (p.id.startsWith('wasm.user.')) return `扩展 (${p.id.slice(10)})`;
    return p.name;
  }

  async function refreshTransferredFiles() {
    try {
      const r = await fetch('/api/plugins/files').then(x => x.json());
      const box = document.getElementById('recent-files');
      const files = (r && r.files) || [];
      if (!files.length) {
        box.style.display = 'none';
        box.innerHTML = '';
        return;
      }
      box.style.display = 'flex';
      box.innerHTML = '';
      for (const f of files.slice(0, 4)) {
        const a = document.createElement('a');
        a.href = `/api/plugins/files/${encodeURIComponent(f.name)}`;
        a.className = 'row sub';
        a.style.textDecoration = 'none';
        const kb = f.bytes >= 1048576 ? `${(f.bytes / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(f.bytes / 1024))} KB`;
        a.innerHTML = `<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:var(--fg-2);">${f.name}</span><span>${kb} ↓</span>`;
        box.appendChild(a);
      }
    } catch (_) {}
  }

  async function uploadFilesToRemote(fileList) {
    if (!fileList || !fileList.length) return;
    for (const file of fileList) {
      showToast(`正在上传 ${file.name} ...`);
      const res = await fetch(`/api/plugins/files?name=${encodeURIComponent(file.name)}&copy_path=1`, {
        method: 'POST',
        body: file
      }).then(r => r.json());
      if (res.ok && res.file) {
        showToast(`已存至远端: ${res.file.name} (路径已复制)`);
      } else {
        showToast(res.error || '上传失败');
      }
    }
    refreshTransferredFiles();
  }

  function triggerSnapshotDownload() {
    const a = document.createElement('a');
    a.href = `/api/plugins/snapshot/${currentMon}`;
    a.download = '';
    document.body.appendChild(a);
    a.click();
    a.remove();
    showToast('已导出 4:4:4 原画无损 PNG');
  }

  async function sendRemoteChord(chord, label) {
    const r = await fetch('/api/plugins/chord', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ chord })
    }).then(x => x.json());
    if (r.ok) showToast(`已触发：${label}`);
    else showToast(r.error || '发送失败');
  }

  async function togglePluginById(pluginId, toastOn, toastOff) {
    const next = !pluginEnabledMap[pluginId];
    pluginEnabledMap[pluginId] = next;
    renderQuickDock();
    await fetch(`/api/plugins/${encodeURIComponent(pluginId)}/toggle`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ enabled: next })
    });
    if (ws && ws.readyState === 1) { inputDv.setUint8(0, 7); ws.send(inputBuf); }
    showToast(next ? toastOn : toastOff);
    if (document.body.classList.contains('panel-open')) refreshPlugins();
  }

  document.getElementById('btn-snap-png').onclick = triggerSnapshotDownload;

  const filePicker = document.getElementById('file-picker');
  document.getElementById('btn-pick-file').onclick = () => filePicker.click();
  filePicker.onchange = () => {
    uploadFilesToRemote(filePicker.files);
    filePicker.value = '';
  };

  for (const cb of document.querySelectorAll('.chord-btn')) {
    cb.onclick = () => sendRemoteChord(cb.dataset.chord, cb.textContent);
  }

  // Right-Side Customizable Floating Quick-Action Dock Catalog & State
  const QUICK_CATALOG = [
    {
      id: 'win_mgr',
      name: '窗口拖拽',
      label: () => '窗口',
      active: () => winModal.classList.contains('open'),
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="8" height="8" rx="1.5"/><rect x="13" y="3" width="8" height="8" rx="1.5"/><rect x="3" y="13" width="8" height="8" rx="1.5"/><rect x="13" y="13" width="8" height="8" rx="1.5"/></svg>',
      run: openWindowManager
    },
    {
      id: 'win_cage',
      name: '弹窗锁屏',
      pluginId: 'window.remote_screen_cage',
      label: () => (pluginEnabledMap['window.remote_screen_cage'] ? '已锁' : '锁窗'),
      active: () => !!pluginEnabledMap['window.remote_screen_cage'],
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>',
      run: () => togglePluginById('window.remote_screen_cage', '已开启：新弹窗将自动锁定在当前查看的屏幕', '已关闭弹窗锁定当前屏')
    },
    {
      id: 'ime',
      name: '中英输入',
      pluginId: 'input.macos_ime_switcher',
      label: () => (currentImeLang === 'zh' ? '中文' : 'EN'),
      active: () => currentImeLang === 'zh',
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="m5 8 6 6"/><path d="m4 14 6-6 2-3"/><path d="M2 5h12"/><path d="M7 2h1"/><path d="m22 22-5-10-5 10"/><path d="M14 18h6"/></svg>',
      run: toggleRemoteIme
    },
    {
      id: 'curtain',
      name: '物理黑屏',
      pluginId: 'privacy.physical_curtain',
      label: () => (pluginEnabledMap['privacy.physical_curtain'] ? '已黑' : '黑屏'),
      active: () => !!pluginEnabledMap['privacy.physical_curtain'],
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8"/><path d="M12 17v4"/><path d="m4 5 16 10"/></svg>',
      run: () => togglePluginById('privacy.physical_curtain', '远端物理显示器已黑屏防窥（远程画面照常）', '远端物理显示器已恢复亮屏')
    },
    {
      id: 'show_desktop',
      name: '显示桌面',
      label: () => '桌面',
      active: () => false,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 15h18"/></svg>',
      run: () => sendRemoteChord('show_desktop', '显示/恢复桌面')
    },
    {
      id: 'overview',
      name: '桌面触发',
      label: () => '概览',
      active: () => false,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/></svg>',
      run: () => sendRemoteChord('overview', '工作区桌面概览')
    },
    {
      id: 'clipboard',
      name: '剪贴板',
      pluginId: 'input.clipboard_bridge',
      label: () => '剪贴',
      active: () => false,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="2" width="8" height="4" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/></svg>',
      run: openClipboard
    },
    {
      id: 'snapshot',
      name: '无损截屏',
      pluginId: 'capture.lossless_snapshot',
      label: () => '截屏',
      active: () => false,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z"/><circle cx="12" cy="13" r="3"/></svg>',
      run: triggerSnapshotDownload
    },
    {
      id: 'alt_tab',
      name: '切换窗口',
      label: () => '切窗',
      active: () => false,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="m16 3 4 4-4 4"/><path d="M20 7H4"/><path d="m8 21-4-4 4-4"/><path d="M4 17h16"/></svg>',
      run: () => sendRemoteChord('alt_tab', 'Alt+Tab 切换窗口')
    },
    {
      id: 'terminal',
      name: '打开终端',
      label: () => '终端',
      active: () => false,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>',
      run: () => sendRemoteChord('terminal', '打开远端终端')
    },
    {
      id: 'file_upload',
      name: '上传文件',
      pluginId: 'transfer.file_drop_portal',
      label: () => '传件',
      active: () => false,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>',
      run: () => filePicker.click()
    },
    {
      id: 'touch_mode',
      name: '触控模式',
      label: () => (trackpadMode ? '触板' : '直触'),
      active: () => trackpadMode,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 3l15 7.5-6.5 2L10 19z"/></svg>',
      run: toggleTouchTrackpadMode
    },
    {
      id: 'top_redact',
      name: '通知打码',
      pluginId: 'wasm.user.opt_top_corner_redact',
      label: () => '打码',
      active: () => !!pluginEnabledMap['wasm.user.opt_top_corner_redact'],
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M9.88 9.88a3 3 0 1 0 4.24 4.24"/><path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68"/><path d="M6.61 6.61A13.526 13.526 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61"/><line x1="2" y1="2" x2="22" y2="22"/></svg>',
      run: () => togglePluginById('wasm.user.opt_top_corner_redact', '已开启右上角通知打码', '已关闭右上角通知打码')
    },
    {
      id: 'cmd_ctrl',
      name: 'Cmd转Ctrl',
      pluginId: 'wasm.cross_os_keymapper',
      label: () => 'Cmd',
      active: () => !!pluginEnabledMap['wasm.cross_os_keymapper'],
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M18 3a3 3 0 0 0-3 3v12a3 3 0 0 0 3 3 3 3 0 0 0 3-3 3 3 0 0 0-3-3H6a3 3 0 0 0-3 3 3 3 0 0 0 3 3 3 3 0 0 0 3-3V6a3 3 0 0 0-3-3 3 3 0 0 0-3 3 3 3 0 0 0 3 3h12a3 3 0 0 0 3-3 3 3 0 0 0-3-3z"/></svg>',
      run: () => togglePluginById('wasm.cross_os_keymapper', '已开启 Mac Cmd 映射 Ctrl', '已关闭 Cmd 映射 Ctrl')
    },
    {
      id: 'eco_vrr',
      name: '静默降频',
      pluginId: 'display.eco_idle_vrr',
      label: () => '省电',
      active: () => !!pluginEnabledMap['display.eco_idle_vrr'],
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M13 2 3 14h9l-1 8 10-12h-9l1-8z"/></svg>',
      run: () => togglePluginById('display.eco_idle_vrr', '已开启静止 15Hz 省电降频', '已锁定全帧率采集')
    },
    {
      id: 'anti_sleep',
      name: '防休眠',
      pluginId: 'power.anti_sleep_keepalive',
      label: () => '防眠',
      active: () => !!pluginEnabledMap['power.anti_sleep_keepalive'],
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2m-7.07-14.93 1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>',
      run: () => togglePluginById('power.anti_sleep_keepalive', '已开启多屏防休眠保活', '已关闭防休眠保活')
    }
  ];

  const PLUGIN_TO_QUICK_ID = {};
  for (const item of QUICK_CATALOG) {
    if (item.pluginId) PLUGIN_TO_QUICK_ID[item.pluginId] = item.id;
  }

  let quickDockPrefs = {
    items: ['win_mgr', 'win_cage', 'ime', 'curtain', 'show_desktop', 'clipboard', 'snapshot'],
    collapsed: false,
    y_ratio: 0.5
  };

  try {
    const cached = JSON.parse(localStorage.getItem('omnidesk_quick_dock') || 'null');
    if (cached && Array.isArray(cached.items)) quickDockPrefs = cached;
  } catch (_) {}

  const quickDockEl = document.getElementById('quick-dock');
  const qdItemsEl = document.getElementById('qd-items');
  const qdPickerEl = document.getElementById('qd-picker');
  const qdGridEl = document.getElementById('qd-grid');
  const qdEditBtn = document.getElementById('qd-edit');
  const qdFoldBtn = document.getElementById('qd-fold');

  function applyQuickDockPosition() {
    const ratio = Math.max(0.15, Math.min(0.85, quickDockPrefs.y_ratio || 0.5));
    quickDockEl.style.top = `${Math.round(ratio * 100)}%`;
    qdPickerEl.style.top = `${Math.round(ratio * 100)}%`;
    quickDockEl.classList.toggle('collapsed', !!quickDockPrefs.collapsed);
    const foldIco = document.getElementById('qd-fold-ico');
    if (foldIco) {
      foldIco.innerHTML = quickDockPrefs.collapsed
        ? '<path d="m15 18-6-6 6-6"/>'
        : '<path d="m9 18 6-6-6-6"/>';
    }
  }

  async function persistQuickDockPrefs() {
    try { localStorage.setItem('omnidesk_quick_dock', JSON.stringify(quickDockPrefs)); } catch (_) {}
    try {
      await fetch('/api/plugins/quick-dock', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(quickDockPrefs)
      });
    } catch (_) {}
  }

  function toggleQuickItemPinned(itemId) {
    const idx = quickDockPrefs.items.indexOf(itemId);
    if (idx >= 0) {
      quickDockPrefs.items.splice(idx, 1);
    } else {
      quickDockPrefs.items.push(itemId);
    }
    renderQuickDock();
    renderQuickPicker();
    if (document.body.classList.contains('panel-open')) refreshPlugins();
    persistQuickDockPrefs();
  }

  function renderQuickDock() {
    applyQuickDockPosition();
    qdItemsEl.innerHTML = '';
    for (const id of quickDockPrefs.items) {
      const spec = QUICK_CATALOG.find(x => x.id === id);
      if (!spec) continue;
      const btn = document.createElement('button');
      btn.className = 'qbtn' + (spec.active() ? ' active' : '');
      btn.title = spec.name;
      btn.innerHTML = `${spec.icon}<span class="qbtn-lbl">${spec.label()}</span>`;
      btn.onclick = () => spec.run();
      qdItemsEl.appendChild(btn);
    }
  }

  function renderQuickPicker() {
    qdGridEl.innerHTML = '';
    for (const spec of QUICK_CATALOG) {
      const pinned = quickDockPrefs.items.includes(spec.id);
      const b = document.createElement('button');
      b.className = 'qd-opt' + (pinned ? ' pinned' : '');
      b.innerHTML = `<span>${spec.name}</span><span>${pinned ? '✓' : '+'}</span>`;
      b.onclick = (e) => {
        e.stopPropagation();
        toggleQuickItemPinned(spec.id);
      };
      qdGridEl.appendChild(b);
    }
  }

  qdEditBtn.onclick = (e) => {
    e.stopPropagation();
    const open = !qdPickerEl.classList.contains('open');
    qdPickerEl.classList.toggle('open', open);
    qdEditBtn.classList.toggle('active', open);
    if (open) renderQuickPicker();
  };

  qdFoldBtn.onclick = (e) => {
    e.stopPropagation();
    quickDockPrefs.collapsed = !quickDockPrefs.collapsed;
    if (quickDockPrefs.collapsed) {
      qdPickerEl.classList.remove('open');
      qdEditBtn.classList.remove('active');
    }
    applyQuickDockPosition();
    persistQuickDockPrefs();
  };

  window.addEventListener('pointerdown', (e) => {
    if (qdPickerEl.classList.contains('open') && !qdPickerEl.contains(e.target) && e.target !== qdEditBtn) {
      qdPickerEl.classList.remove('open');
      qdEditBtn.classList.remove('active');
    }
  });

  // Vertical Y-drag along right edge via `#qd-grip`
  const qdGrip = document.getElementById('qd-grip');
  let gripDragId = null;
  qdGrip.addEventListener('pointerdown', (e) => {
    gripDragId = e.pointerId;
    qdGrip.setPointerCapture(e.pointerId);
    e.preventDefault();
  });
  qdGrip.addEventListener('pointermove', (e) => {
    if (e.pointerId !== gripDragId) return;
    quickDockPrefs.y_ratio = Math.max(0.15, Math.min(0.85, e.clientY / Math.max(1, window.innerHeight)));
    applyQuickDockPosition();
  });
  qdGrip.addEventListener('pointerup', (e) => {
    if (e.pointerId !== gripDragId) return;
    gripDragId = null;
    try { qdGrip.releasePointerCapture(e.pointerId); } catch (_) {}
    persistQuickDockPrefs();
  });

  // Drag-and-Drop File Portal directly onto screen
  const dropMask = document.getElementById('drop-mask');
  let dragDepth = 0;
  window.addEventListener('dragenter', (e) => {
    if (e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files')) {
      e.preventDefault();
      dragDepth++;
      dropMask.classList.add('open');
    }
  });
  window.addEventListener('dragover', (e) => {
    if (dropMask.classList.contains('open')) e.preventDefault();
  });
  window.addEventListener('dragleave', () => {
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) dropMask.classList.remove('open');
  });
  window.addEventListener('drop', (e) => {
    if (e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files.length > 0) {
      e.preventDefault();
      dragDepth = 0;
      dropMask.classList.remove('open');
      uploadFilesToRemote(e.dataTransfer.files);
    }
  });

  async function syncPluginStateMap() {
    try {
      const res = await fetch('/api/plugins').then(r => r.json());
      for (const p of res.plugins || []) pluginEnabledMap[p.id] = !!p.enabled;
      renderQuickDock();
    } catch (_) {}
  }

  async function refreshPlugins() {
    refreshTransferredFiles();
    const res = await fetch('/api/plugins').then(r => r.json());
    const wrap = document.getElementById('plugin-list');
    wrap.innerHTML = '';
    for (const p of res.plugins || []) {
      pluginEnabledMap[p.id] = !!p.enabled;
      const qid = PLUGIN_TO_QUICK_ID[p.id];
      const isPinned = qid ? quickDockPrefs.items.includes(qid) : false;
      const row = document.createElement('div');
      row.className = 'row';
      row.innerHTML = `
        <span style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;min-width:0;flex:1;" title="${p.description || p.id}">${shortPluginLabel(p)}</span>
        ${qid ? `<button class="pin-chip${isPinned ? ' pinned' : ''}" type="button" title="固定到右侧悬浮栏">${isPinned ? '已悬浮' : '+悬浮'}</button>` : ''}
        <label class="sw">
          <input type="checkbox" ${p.enabled ? 'checked' : ''} />
          <span class="sw-track"></span>
        </label>
      `;
      if (qid) {
        row.querySelector('.pin-chip').onclick = () => toggleQuickItemPinned(qid);
      }
      row.querySelector('input').onchange = async (ev) => {
        pluginEnabledMap[p.id] = ev.target.checked;
        renderQuickDock();
        await fetch(`/api/plugins/${encodeURIComponent(p.id)}/toggle`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ enabled: ev.target.checked })
        });
        if (ws && ws.readyState === 1) { inputDv.setUint8(0, 7); ws.send(inputBuf); }
        refreshImeStatus();
      };
      wrap.appendChild(row);
    }
    renderQuickDock();
  }

  // Optional Single-Line AI Assist
  const aiInput = document.getElementById('ai-input');
  const aiOut = document.getElementById('ai-out');
  document.getElementById('btn-dx-act').onclick = async () => {
    const instruction = aiInput.value.trim();
    if (!instruction) return;
    aiOut.style.display = 'block';
    aiOut.textContent = '执行中...';
    const res = await fetch('/api/ai/dx-mouse', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ monitor_id: currentMon, instruction })
    }).then(r => r.json());
    aiOut.textContent = res.ok === false
      ? `失败：${res.error || '未知错误'}`
      : `已完成 (${res.fires ?? '-'} 步 · ${res.median_infer_ms ?? '-'} ms)`;
  };
  document.getElementById('btn-vlm-ask').onclick = async () => {
    const prompt = aiInput.value.trim() || '简述当前屏幕内容';
    aiOut.style.display = 'block';
    aiOut.textContent = '分析中...';
    const res = await fetch('/api/ai/vlm', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ monitor_id: currentMon, prompt })
    }).then(r => r.json());
    aiOut.textContent = res.answer || res.error || '';
  };

  // Unfamiliar IP Auth & Trusted Device Registry
  const authGate = document.getElementById('auth-gate');
  const authPwInput = document.getElementById('auth-password');
  const otpInputs = Array.from(document.querySelectorAll('.otp-digit'));

  function openLoginGate(note, isPreview, totpRequired = true) {
    document.getElementById('auth-ip-note').textContent = note;
    document.getElementById('auth-err').textContent = '';
    document.getElementById('btn-auth-cancel').style.display = isPreview ? 'inline-flex' : 'none';
    document.getElementById('otp-wrap').style.display = totpRequired ? 'flex' : 'none';
    authPwInput.value = '';
    otpInputs.forEach(i => { i.value = ''; });
    authGate.classList.add('open');
    setTimeout(() => authPwInput.focus(), 40);
  }

  authPwInput.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      if (document.getElementById('otp-wrap').style.display !== 'none') otpInputs[0].focus();
      else submitLogin();
    }
  });

  otpInputs.forEach((inp, idx) => {
    inp.addEventListener('input', () => {
      inp.value = inp.value.replace(/\D/g, '').slice(-1);
      if (inp.value && idx < 5) otpInputs[idx + 1].focus();
      const full = otpInputs.map(x => x.value).join('');
      if (full.length === 6 && authPwInput.value.trim()) submitLogin();
    });
    inp.addEventListener('keydown', (e) => {
      if (e.key === 'Backspace' && !inp.value && idx > 0) otpInputs[idx - 1].focus();
      if (e.key === 'Enter') submitLogin();
    });
    inp.addEventListener('paste', (e) => {
      e.preventDefault();
      const digits = (e.clipboardData.getData('text') || '').replace(/\D/g, '').slice(0, 6);
      for (let i = 0; i < digits.length; i++) otpInputs[i].value = digits[i];
      if (digits.length === 6 && authPwInput.value.trim()) submitLogin();
    });
  });

  async function submitLogin() {
    const password = authPwInput.value.trim();
    const code = otpInputs.map(x => x.value).join('');
    if (!password) {
      document.getElementById('auth-err').textContent = '请输入密码';
      authPwInput.focus();
      return;
    }
    const res = await fetch('/api/auth/login', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ password, code })
    }).then(r => r.json());
    if (res.ok) {
      authGate.classList.remove('open');
      await bootApp();
    } else {
      document.getElementById('auth-err').textContent = res.error || '验证未通过';
      otpInputs.forEach(i => { i.value = ''; });
      otpInputs[0].focus();
    }
  }
  document.getElementById('btn-auth-submit').onclick = submitLogin;
  document.getElementById('btn-auth-cancel').onclick = () => authGate.classList.remove('open');

  async function refreshSecurity() {
    const sec = await fetch('/api/security/overview').then(r => r.json());
    document.getElementById('sec-your-ip').textContent = sec.your_ip || '--';
    document.getElementById('sec-count').textContent =
      `共 ${sec.total_connected_devices || 0} 台 · 在线 ${sec.online_devices_count || 0}`;
    document.getElementById('chk-totp-en').checked = !!sec.totp_enabled;
    document.getElementById('chk-totp-loopback').checked = !!sec.require_auth_on_loopback;
    document.getElementById('pw-hint').textContent = sec.is_default_password
      ? `默认: ${sec.default_password_hint || 'omnidesk2026'}`
      : '已修改';
    document.getElementById('totp-qr').innerHTML = sec.totp_qr_svg || '';

    const rawSecret = sec.totp_secret_base32 || '';
    const secCode = document.getElementById('totp-secret');
    secCode.textContent = rawSecret.replace(/(.{4})/g, '$1 ').trim();
    secCode.onclick = () => {
      navigator.clipboard?.writeText(rawSecret);
      showToast('已复制密钥');
    };

    const list = document.getElementById('device-list');
    list.innerHTML = '';
    for (const d of sec.trusted_devices || []) {
      const r = document.createElement('div');
      r.className = 'row';
      r.style.padding = '4px 0';
      r.style.borderTop = '1px solid rgba(255,255,255,0.05)';
      const meta = [d.is_self ? '本机' : null, d.is_online ? '在线' : null].filter(Boolean).join(' · ');
      r.innerHTML = `
        <div style="min-width:0;">
          <code style="font-size:11.5px;">${d.ip}</code>
          ${meta ? `<span class="sub"> (${meta})</span>` : ''}
        </div>
        <button class="btn" style="height:24px;padding:0 8px;">移除</button>
      `;
      r.querySelector('button').onclick = async () => {
        const res = await fetch('/api/security/device', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ op: 'remove', ip: d.ip })
        }).then(x => x.json());
        if (!res.ok && res.error) showToast(res.error);
        refreshSecurity();
      };
      list.appendChild(r);
    }

    const pends = sec.pending_stranger_ips || [];
    document.getElementById('pending-ips').textContent = pends.length
      ? `待验证 IP: ${pends.map(p => p.ip).join(', ')}`
      : '';
  }

  document.getElementById('btn-save-pw').onclick = async () => {
    const pw = document.getElementById('new-pw-input').value.trim();
    if (!pw) return;
    const r = await fetch('/api/security/password', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ new_password: pw })
    }).then(x => x.json());
    if (!r.ok && r.error) showToast(r.error);
    else {
      document.getElementById('new-pw-input').value = '';
      showToast('密码已更新');
      refreshSecurity();
    }
  };

  document.getElementById('btn-add-ip').onclick = async () => {
    const ip = document.getElementById('manual-ip-input').value.trim();
    if (!ip) return;
    const r = await fetch('/api/security/device', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ op: 'add', ip })
    }).then(x => x.json());
    if (!r.ok && r.error) showToast(r.error);
    else {
      document.getElementById('manual-ip-input').value = '';
      showToast('已添加信任 IP');
      refreshSecurity();
    }
  };

  document.getElementById('chk-totp-en').onchange = async (e) => {
    await fetch('/api/security/flags', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ totp_enabled: e.target.checked })
    });
    refreshSecurity();
  };
  document.getElementById('chk-totp-loopback').onchange = async (e) => {
    await fetch('/api/security/flags', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ require_auth_on_loopback: e.target.checked })
    });
    refreshSecurity();
  };
  document.getElementById('btn-preview-auth').onclick = () => {
    openLoginGate('登录界面预览', true, document.getElementById('chk-totp-en').checked);
  };
  document.getElementById('btn-rotate-totp').onclick = async () => {
    await fetch('/api/security/rotate-totp', { method: 'POST' });
    refreshSecurity();
  };

  async function bootApp() {
    isAuthenticated = true;
    try {
      const qRes = await fetch('/api/plugins/quick-dock').then(r => r.json());
      if (qRes && qRes.ok && qRes.prefs && Array.isArray(qRes.prefs.items)) {
        quickDockPrefs = qRes.prefs;
      }
    } catch (_) {}
    await Promise.all([refreshTopology(), refreshImeStatus(), syncPluginStateMap()]);
    renderQuickDock();
    connectStream(currentMon);
  }

  (async () => {
    const auth = await fetch('/api/auth/status').then(r => r.json());
    if (!auth.authenticated) {
      openLoginGate(`当前 IP (${auth.ip}) 首次接入需验证`, false, !!auth.totp_enabled);
    } else {
      await bootApp();
    }
  })();
})();
</script>
</body>
</html>
"###;
