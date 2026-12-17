pub const STUDIO_HTML: &str = concat!(
    r###"<!DOCTYPE html>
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
    /* Resize in step with the sliding settings panel. */
    transition: padding 0.2s cubic-bezier(0.16, 1, 0.3, 1);
  }
  body.zen #stage,
  body.is-fullscreen #stage { padding: 0; }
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
    transition: border-radius 0.18s ease, border-color 0.18s ease;
  }
  body.zen #canvas-frame,
  body.is-fullscreen #canvas-frame {
    border-radius: 0;
    border-color: transparent;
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
  body.zen canvas#screen,
  body.is-fullscreen canvas#screen { max-height: 100dvh; max-width: 100vw; }

  /* A keyboard stop outside the remote input target. No pointer hit area over the stream. */
  #remote-entry, #remote-hint {
    position: fixed;
    left: 10px;
    top: calc(46px + env(safe-area-inset-top, 0px));
    z-index: 51;
    max-width: calc(100vw - 100px);
    padding: 7px 10px;
    border: 1px solid var(--border-hi);
    border-radius: 8px;
    background: var(--surface-solid);
    color: var(--fg);
    font: inherit;
    font-size: 13px;
  }
  #remote-entry:not(:focus), #remote-hint { clip-path: inset(50%); pointer-events: none; }
  #screen:focus-visible + #remote-hint, body:has(#mobile-ime:focus-visible) #remote-hint { clip-path: none; }
  #remote-entry:focus, #panel :focus-visible { outline: 2px solid var(--fg); outline-offset: 2px; }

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
  body.zen #topbar,
  body.is-fullscreen.mobile:not(.fs-bar-open) #topbar {
    visibility: hidden;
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
  body.zen #zen-pill,
  body.is-fullscreen.mobile:not(.fs-bar-open) #zen-pill { display: inline-flex; }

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
  #quick-dock, #qd-picker {
    --qd-width: 66px;
    --qd-edge: 10px;
    --qd-inset: 10px;
    --qd-y: 50dvh;
    position: fixed;
    top: var(--qd-y);
    max-height: calc(100dvh - 2 * var(--qd-inset));
    /* Constrain the preferred center as items are added or the viewport shrinks. */
    transform: translateY(clamp(calc(var(--qd-inset) - var(--qd-y)), -50%,
      calc(100dvh - var(--qd-inset) - var(--qd-y) - 100%)));
  }
  body.panel-open:not(.mobile) :is(#quick-dock, #qd-picker) { --qd-edge: 330px; }
  #quick-dock {
    right: var(--qd-edge);
    width: var(--qd-width);
    padding: 4px;
    border-radius: 12px;
    background: rgba(17, 17, 20, 0.94);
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
  #quick-dock.collapsed {
    width: 44px;
    right: 0;
    border-color: #689bd6;
    background: #193657;
    border-right: none;
    border-radius: 12px 0 0 12px;
    padding: 0;
  }
  body.panel-open:not(.mobile) #quick-dock.collapsed {
    right: 322px;
  }
  #quick-dock.collapsed #qd-fold {
    flex-direction: column;
    gap: 4px;
    height: 68px;
    color: white;
  }
  #quick-dock.collapsed #qd-fold-ico {
    transform: rotate(180deg);
    width: 24px;
    height: 24px;
  }
  #quick-dock.collapsed #qd-items,
  #quick-dock.collapsed #qd-edit,
  #quick-dock.collapsed #qd-grip,
  #quick-dock.collapsed .qd-sep {
    display: none;
  }

  #qd-grip {
    width: 100%;
    height: 16px;
    flex: none;
    touch-action: none;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: ns-resize;
    color: var(--fg-2);
  }
  #qd-grip::before {
    content: "";
    width: 24px;
    height: 3px;
    border-radius: 2px;
    background: currentColor;
  }
  #qd-grip:hover { color: var(--fg); }

  #qd-items {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    width: 100%;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    touch-action: pan-y;
  }

  .qbtn {
    position: relative;
    width: 100%;
    flex: none;
    height: 48px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: #d4d4dc;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    cursor: pointer;
    font-family: inherit;
    transition: background 0.14s, color 0.14s;
  }
  .qbtn svg { width: 20px; height: 20px; }
  :is(#quick-dock, #qd-picker) button:focus-visible {
    outline: 2px solid #93c5fd;
    outline-offset: -2px;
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
    font-size: 13px;
    font-weight: 600;
    line-height: 16px;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .qbtn[data-item="curtain"][aria-pressed="mixed"] { color: #f9d694; }
  .qbtn[data-item="curtain"] { padding-inline: 0; }
  .qd-sep {
    flex: none;
    width: 76%;
    height: 1px;
    margin: 2px 0;
    background: rgba(255, 255, 255, 0.08);
  }
  .qmini {
    width: 100%;
    height: 34px;
    flex: none;
    border: none;
    border-radius: 7px;
    background: transparent;
    color: #d4d4dc;
    font: inherit;
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 2px;
    cursor: pointer;
    transition: background 0.14s, color 0.14s;
  }
  .qmini:hover, .qmini.active {
    color: var(--fg);
    background: rgba(255, 255, 255, 0.08);
  }

  #qd-edit {
    color: #dbeafe;
    border: 1px solid #405e84;
    background: #20344f;
  }
  #qd-edit:hover, #qd-edit.active { color: white; background: #315885; }
  .qmini svg { width: 18px; height: 18px; }

  /* Quick-Dock Item Customizer Popover */
  #qd-picker {
    right: calc(var(--qd-edge) + var(--qd-width) + 8px);
    width: min(304px, 100vw - var(--qd-width) - 26px);
    overflow-y: auto;
    overscroll-behavior: contain;
    touch-action: pan-y;
    padding: 10px;
    border-radius: 10px;
    background: var(--surface-solid);
    border: 1px solid var(--border-hi);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.65);
    display: none;
    flex-direction: column;
    gap: 8px;
    z-index: 56;
    font-size: 15px;
  }
  #qd-picker.open { display: flex; }
  #qd-picker > * { flex: none; }
  #qd-picker .sub { font-size: 13px; color: #b4b4bf; }
  .qd-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 5px;
  }
  .qd-opt {
    min-height: 36px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: rgba(255, 255, 255, 0.03);
    color: #d4d4dc;
    font-size: 14px;
    font-weight: 500;
    display: flex;
    align-items: center;
    justify-content: space-between;
    cursor: pointer;
    font-family: inherit;
    transition: background 0.12s, color 0.12s, border-color 0.12s;
  }
  .qd-opt:hover { color: var(--fg); border-color: var(--border-hi); }
  .qd-opt.pinned, .qd-app-opt.pinned {
    background: #20344f;
    border-color: #405e84;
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
    bottom: calc(52px + env(safe-area-inset-bottom, 0px));
    left: 50%;
    transform: translateX(-50%);
    width: min(460px, calc(100vw - 12px));
    padding: 6px;
    border-radius: 12px;
    background: rgba(17, 17, 20, 0.94);
    backdrop-filter: blur(20px);
    -webkit-backdrop-filter: blur(20px);
    border: 1px solid var(--border-hi);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.58);
    display: none;
    flex-direction: column;
    gap: 6px;
    z-index: 62;
  }
  #key-strip.open { display: flex; }
  .kstrip-keys {
    display: flex;
    align-items: center;
    gap: 4px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .kstrip-keys::-webkit-scrollbar { display: none; }
  .kstrip-ime-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  #mobile-ime {
    flex: 1;
    min-width: 0;
    height: 34px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid var(--border-hi);
    background: rgba(255, 255, 255, 0.06);
    color: var(--fg);
    font-size: 14px;
    outline: none;
  }
  #mobile-ime:focus {
    border-color: rgba(255, 255, 255, 0.45);
    background: rgba(255, 255, 255, 0.09);
  }
  #btn-ime-send {
    height: 34px;
    padding: 0 12px;
    border-radius: 8px;
    border: 1px solid var(--border-hi);
    background: var(--inv-bg);
    color: var(--inv-fg);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    flex-shrink: 0;
  }

  /* Windows-App-style Floating Virtual Mouse Joystick Pod */
  #vmouse-pod {
    position: fixed;
    right: 12px;
    bottom: calc(54px + env(safe-area-inset-bottom, 0px));
    width: 138px;
    padding: 8px;
    border-radius: 14px;
    background: rgba(17, 17, 20, 0.86);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    border: 1px solid rgba(255, 255, 255, 0.14);
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.55);
    display: none;
    flex-direction: column;
    align-items: center;
    gap: 7px;
    z-index: 47;
    touch-action: none;
    user-select: none;
  }
  #vmouse-pod.open { display: flex; }
  .vm-head {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    cursor: move;
  }
  .vm-grip {
    flex: 1;
    height: 16px;
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 10px;
    color: var(--fg-2);
  }
  .vm-grip::before {
    content: "";
    width: 18px;
    height: 3px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.28);
  }
  #vm-stick {
    position: relative;
    width: 92px;
    height: 92px;
    border-radius: 50%;
    background: radial-gradient(circle at center, rgba(255,255,255,0.08) 0%, rgba(255,255,255,0.02) 70%);
    border: 1px solid rgba(255, 255, 255, 0.16);
    display: flex;
    align-items: center;
    justify-content: center;
    touch-action: none;
  }
  #vm-stick::after {
    content: "";
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.18);
    pointer-events: none;
  }
  #vm-puck {
    position: absolute;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    background: rgba(244, 244, 246, 0.92);
    border: 2px solid rgba(0, 0, 0, 0.45);
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.45);
    pointer-events: none;
    transform: translate3d(0, 0, 0);
  }
  .vm-btns {
    width: 100%;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
  }
  .vm-btn {
    height: 26px;
    border-radius: 7px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    background: rgba(255, 255, 255, 0.06);
    color: var(--fg);
    font-size: 11px;
    font-weight: 500;
    cursor: pointer;
    padding: 0;
  }
  .vm-btn:active { background: var(--inv-bg); color: var(--inv-fg); }
  .vm-btn.active { background: var(--inv-bg); color: var(--inv-fg); font-weight: 600; }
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

  #mic-banner:not([hidden]) {
    position: fixed; z-index: 500; top: calc(54px + env(safe-area-inset-top, 0px));
    left: 50%; transform: translateX(-50%); width: max-content; max-width: calc(100vw - 16px);
    display: flex; align-items: center; gap: 12px; padding: 6px 6px 6px 14px;
    background: #78350f; color: white; border: 1px solid #fef3c7; border-radius: 12px;
    box-shadow: 0 4px 20px #0008; font-size: 14px; font-weight: 650;
  }
  #mic-banner[data-capturing="true"] { background: #b91c1c; border-color: #fecaca; }
  #mic-stop { flex: none; color: #7f1d1d; background: white; height: 38px; font-size: 14px; font-weight: 700; }
  #mic-indicator { min-width: 0; overflow-wrap: anywhere; }
  #mic-start:disabled { opacity: .5; cursor: default; }
  #mic-status { overflow-wrap: anywhere; }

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
  #plugin-list .sw input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    scroll-margin-block: 4px;
  }
  #plugin-list .sw input:focus-visible + .sw-track {
    outline: 2px solid #93c5fd;
    outline-offset: 2px;
  }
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
  .sw input:focus-visible + .sw-track { outline: 2px solid #93c5fd; outline-offset: 2px; }
  #curtain-switch:indeterminate + .sw-track { background: #61451e; }
  #curtain-switch:indeterminate + .sw-track::before {
    transform: translateX(7.5px);
    background: #f9d694;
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

  #unsent-ime {
    position: fixed;
    top: calc(86px + env(safe-area-inset-top, 0px));
    left: 10px;
    z-index: 50;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--border-hi);
    background: var(--surface-solid);
    font-size: 13px;
  }
  #unsent-ime summary { cursor: pointer; }
  #unsent-ime textarea { display: block; width: min(280px, 70vw); margin: 8px 0; user-select: text; }

  /* Subtle Monochrome Toast */
  #toast {
    position: fixed;
    top: calc(50px + env(safe-area-inset-top, 0px));
    left: 50%;
    width: max-content;
    max-width: calc(100vw - 28px);
    text-align: center;
    text-wrap: balance;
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
  #toast.snapshot-notice {
    width: max-content;
    max-width: calc(100vw - 24px);
    text-wrap: balance;
  }
  #toast.show {
    opacity: 1;
    transform: translateX(-50%) translateY(0);
  }

  @media (max-width: 1080px) {
    .m-full { display: none; }
    .m-short { display: inline; }
  }

  @media (max-width: 900px) {
    .desktop-only { display: none !important; }
    #stage { padding: 48px 4px 56px; }
    body.is-fullscreen #stage { padding: 0; }
    canvas#screen { max-height: calc(100dvh - 108px); }
    body.is-fullscreen canvas#screen { max-height: 100dvh; max-width: 100vw; }
    body.is-fullscreen #touch-bar {
      background: rgba(17, 17, 20, 0.72);
      border-color: rgba(255, 255, 255, 0.08);
    }
    body.is-fullscreen #quick-dock:not(.collapsed):not(:active) {
      opacity: 0.9;
    }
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
    #quick-dock, #qd-picker {
      --qd-width: 62px;
      --qd-edge: 6px;
      --qd-inset: calc(48px + env(safe-area-inset-bottom, 0px));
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
  #win-modal {
    --wm-rail: clamp(216px, 22vw, 258px);
    --wm-line: #30343e;
    --wm-faint: #a6afc0;
    --wm-accent: #9bb9ff;
    --wm-rail-bg: #171a21;
    --wm-main: #1d2028;
    color-scheme: dark;
    padding: clamp(12px, 3vmin, 32px);
    background: rgba(5, 8, 15, .72);
  }
  #win-modal [hidden] { display: none !important; }
  #win-modal button {
    border: 0;
    font: inherit;
    text-align: inherit;
    color: inherit;
    background: none;
    cursor: pointer;
    border-radius: 10px;
    min-width: 0;
    min-height: 44px;
    touch-action: manipulation;
  }
  #win-modal button:disabled { cursor: progress; opacity: .64; }
  #win-modal button:focus-visible { outline: 2px solid var(--wm-accent); outline-offset: -2px; }
  #win-modal svg {
    flex: none;
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    pointer-events: none;
  }
  #win-modal .wm-box {
    display: grid;
    grid-template-columns: var(--wm-rail) minmax(0, 1fr);
    grid-template-rows: 80px minmax(0, 1fr) 60px;
    position: relative;
    width: min(1056px, 100%);
    height: min(780px, 92dvh, 100%);
    color: #f3f5fa;
    background: var(--wm-main);
    border: 1px solid #414651;
    border-radius: 20px;
    font-size: 15px;
    line-height: 1.4;
    box-shadow: 0 28px 90px #0009;
    overflow: hidden;
    min-width: 0;
  }
  #win-modal .wm-box:has(#wm-actions:not([hidden])) #wm-grid { overflow: hidden; }
  .wm-head, .wm-foot { grid-column: 1 / -1; display: grid; align-items: center; }
  .wm-head {
    grid-template-columns: var(--wm-rail) minmax(0, 1fr) 48px 48px;
    border-bottom: 1px solid var(--wm-line);
    padding-right: 14px;
  }
  #wm-title {
    font-size: 21px;
    font-weight: 650;
    display: flex;
    gap: 12px;
    align-items: center;
    padding-left: 24px;
  }
  #win-modal #wm-title svg { width: 27px; height: 27px; color: var(--wm-accent); }
  .wm-search {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 0 18px 0 22px;
    height: 46px;
    padding: 0 14px;
    background: #12151b;
    color: var(--wm-faint);
    border: 1px solid #373c48;
    border-radius: 12px;
  }
  .wm-search:focus-within { border-color: #7899db; color: var(--wm-accent); }
  #wm-filter {
    min-width: 0;
    flex: 1;
    background: none;
    color: #f8faff;
    border: 0;
    outline: none;
    user-select: text;
    font: inherit;
    font-size: 16px;
    height: 100%;
  }
  #wm-filter::placeholder { color: #99a3b6; }
  #wm-count { font-size: 14px; color: var(--wm-faint); white-space: nowrap; }
  #win-modal .wm-icon-btn {
    display: grid;
    place-items: center;
    width: 44px;
    color: #bdc6d5;
    flex: none;
  }
  #win-modal .wm-icon-btn:hover, #win-modal button.wm-view:hover, #wm-actions button:hover,
  #win-modal #btn-wm-cage:hover { color: white; background: #ffffff10; }
  #wm-screens, #wm-grid, #wm-actions {
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
    touch-action: pan-y;
    scrollbar-color: #525865 transparent;
  }
  #wm-screens {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 18px 12px;
    background: var(--wm-rail-bg);
    border-right: 1px solid var(--wm-line);
  }
  #win-modal .wm-screen {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    flex: none;
    min-height: 72px;
    color: #e5e9f3;
    border: 1px solid transparent;
  }
  #win-modal .wm-screen:first-child { min-height: 52px; padding-left: 16px; gap: 19px; }
  #win-modal .wm-screen:hover { background: #ffffff09; }
  #win-modal .wm-screen[aria-pressed="true"] { color: #ccddff; background: #283753; }
  .wm-screen-info { flex: 1; min-width: 0; }
  .wm-screen-info b, .wm-screen-info small, .wm-sub, .wm-mon-label, .wm-action-label, #wm-status {
    display: block; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }
  .wm-screen-info b { font-size: 16px; font-weight: 600; }
  .wm-screen-info small { margin-top: 3px; color: var(--wm-faint); font-size: 13px; }
  .wm-screen.current small { color: #82debd; }
  .wm-screen-count { font-size: 14px; color: #bac5d9; font-variant-numeric: tabular-nums; }
  .wm-screen-heading { margin: 19px 12px 2px; font-size: 14px; color: var(--wm-faint); }
  .wm-monitor {
    flex: none;
    position: relative;
    width: 36px;
    height: 24px;
    margin-bottom: 4px;
    border: 2px solid #a7b0c2;
    border-radius: 5px;
    background: radial-gradient(ellipse at 83% 108%, var(--screen-color) 0 44%, transparent 46%),
      radial-gradient(ellipse at 0 104%, #fff3 0 54%, transparent 56%),
      linear-gradient(130deg, var(--screen-color), #263454 92%);
  }
  .wm-monitor::after {
    content: ''; position: absolute; width: 16px; height: 2px; bottom: -6px;
    left: 50%; transform: translateX(-50%); border-radius: 5px; background: #a7b0c2;
  }
  #wm-grid {
    padding: 8px 16px 20px 20px;
    scrollbar-gutter: stable;
    scroll-padding-top: 56px;
    scroll-padding-bottom: 8px;
  }
  .wm-group:not([hidden]) ~ .wm-group { margin-top: 12px; }
  .wm-group-head {
    position: sticky;
    top: -8px;
    z-index: 1;
    background: var(--wm-main);
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 50px;
    padding-left: 10px;
    border-bottom: 1px solid var(--wm-line);
    margin-bottom: 4px;
  }
  .wm-group-head::before, .wm-action-dot {
    content: ''; width: 9px; height: 9px; border-radius: 50%; background: var(--screen-color); flex: none;
  }
  .wm-mon-label { font-size: 15px; font-weight: 650; color: #d6dcea; }
  #win-modal .wm-view {
    display: flex; align-items: center; gap: 5px; margin-left: auto;
    font-size: 14px; color: var(--wm-faint); padding: 0 10px; flex: none;
  }
  #win-modal .wm-view svg, #win-modal .wm-primary svg { width: 17px; height: 17px; }
  .wm-win { display: flex; align-items: center; border-radius: 12px; padding-right: 6px; }
  .wm-win.chosen { background: #2a3955; }
  #win-modal .wm-open {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 70px;
    padding: 10px 8px 10px 14px;
  }
  .wm-app-icon {
    display: grid; place-items: center; width: 40px; height: 40px;
    border-radius: 12px; flex: none; font-weight: 650; font-size: 18px;
    color: var(--app-color); background: var(--app-bg); border: 1px solid #ffffff0e;
  }
  #win-modal .wm-app-icon svg { width: 24px; height: 24px; }
  .wm-window-text { flex: 1; min-width: 0; }
  .wm-win-title {
    display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2;
    overflow-wrap: anywhere; overflow: hidden; font-size: 17px; line-height: 1.35;
    font-weight: 550; color: #f6f8fe;
  }
  .wm-sub { color: #afb9ca; font-size: 14px; margin-top: 3px; }
  .wm-sub em { font-style: normal; color: #86e1bf; }
  .wm-primary {
    display: inline-flex; gap: 7px; align-items: center; justify-content: center;
    background: #aac6ff; color: #101e39; font-weight: 650;
    min-height: 44px; border-radius: 10px; padding: 0 15px; flex: none;
    visibility: hidden;
  }
  .chosen .wm-primary { visibility: visible; }
  .wm-open:hover .wm-primary { background: #c2d7ff; }
  #win-modal .wm-more svg { width: 23px; height: 23px; }
  .wm-win.arrived { box-shadow: inset 4px 0 #71e1b4; background: #21433f; }
  .wm-win[aria-busy="true"] { background: #334464; }
  .wm-win.dragging { opacity: .4; }
  #win-modal.moving .wm-screen[data-mon-id]:not(.origin) {
    background: #223552; border: 1px dashed #86b6ff; color: white;
  }
  #win-modal.moving .wm-screen.origin { opacity: .55; }
  #win-modal.moving .wm-screen:not(.origin) small { font-size: 0; }
  #win-modal.moving .wm-screen:not(.origin) small::after { content: '拖到此处'; font-size: 14px; }
  #win-modal.moving .wm-screen.drag-over small::after { content: '松开以移动'; }
  #win-modal.moving .wm-screen.drag-over:not(.origin), #win-modal .wm-group.drag-over {
    outline: 2px solid #8bf2ce; outline-offset: -2px; background: #17483e; border-radius: 12px;
  }
  .wm-screen.drag-over small { color: #9effdc; font-weight: 600; }
  #win-modal.moving .wm-primary { visibility: hidden; }
  .wm-empty {
    display: grid; justify-items: center; align-content: center; gap: 10px; color: var(--wm-faint);
    text-align: center; padding: 24px 10px; min-height: 160px;
  }
  .wm-group:has(.wm-empty:not([hidden])) { height: 100%; }
  .wm-group .wm-empty { height: calc(100% - 56px); }
  #wm-no-results { height: 85%; }
  .wm-empty strong { font-size: 18px; color: #dde4f1; }
  #win-modal .wm-empty button { padding: 0 16px; background: #344566; color: #e3edff; }
  #win-modal .wm-empty svg { width: 34px; height: 34px; }
  #wm-actions {
    position: absolute; right: 22px; width: min(318px, calc(100% - 24px));
    max-height: calc(100% - 24px); padding: 8px;
    border: 1px solid #505767; background: #272b35; border-radius: 16px;
    box-shadow: 0 18px 48px #0008, 0 3px 10px #0005; z-index: 2;
  }
  .wm-details { padding: 9px 12px 13px; overflow-wrap: anywhere; max-height: 26dvh; overflow: auto; }
  .wm-action-head { display: grid; grid-template-columns: minmax(0,1fr) 44px; align-items: start; }
  #wm-actions .wm-icon-btn { padding: 0; }
  .wm-details small { display: block; color: #bec8d9; margin-top: 5px; font-size: 14px; }
  .wm-targets { border-block: 1px solid #424754; padding: 6px 0; margin-bottom: 4px; }
  .wm-targets > span { display: block; padding: 4px 12px; color: #b3bed0; font-size: 14px; }
  #wm-actions button { padding: 0 12px; display: flex; align-items: center; gap: 12px; width: 100%; min-height: 46px; }
  #wm-actions button[data-act="close"] { color: #ffabb3; }
  #wm-actions .wm-action-dot { margin: 0 5px; }
  #wm-actions .wm-action-label { flex: 1; white-space: normal; overflow-wrap: anywhere; }
  .wm-foot { grid-template-columns: var(--wm-rail) minmax(0, 1fr); border-top: 1px solid var(--wm-line); }
  #win-modal #btn-wm-cage { padding: 0 10px; margin: 0 12px; display: flex; align-items: center; justify-content: space-between; font-size: 14px; }
  .wm-switch { background: #505767; width: 35px; border-radius: 20px; padding: 3px; flex: none; }
  .wm-switch::before { content: ''; display: block; width: 15px; height: 15px; border-radius: 50%; background: white; }
  #btn-wm-cage.on .wm-switch { background: #4381ea; }
  #btn-wm-cage.on .wm-switch::before { margin-left: auto; }
  .wm-feedback-line { display: flex; gap: 12px; align-items: center; color: var(--wm-faint); padding: 0 24px; font-size: 14px; min-width: 0; }
  .wm-shortcuts { flex: none; margin-left: auto; }
  .wm-shortcuts kbd { font: inherit; padding: 1px 6px; margin-right: 3px; background: #2b303b; border: 1px solid #454d5d; border-radius: 5px; }
  #wm-status[data-kind]:not([data-kind=""]) { font-size: 15px; color: #b5cdff; }
  #wm-status[data-kind]:not([data-kind=""]) + .wm-shortcuts { display: none; }
  #wm-status[data-kind="success"]:not(:empty) { color: #87ebc3; }
  #wm-status[data-kind="error"]:not(:empty) { color: #ffabb3; }
  #wm-selection { position: absolute; width: 1px; height: 1px; clip-path: inset(50%); overflow: hidden; }
  @media (min-width: 901px) and (max-height: 680px) {
    #win-modal .wm-box { grid-template-rows: 72px minmax(0, 1fr) 56px; }
    #win-modal .wm-open { min-height: 66px; padding-block: 8px; }
    .wm-group:not([hidden]) ~ .wm-group { margin-top: 6px; }
  }
  @media (min-width: 1200px) and (min-height: 760px) {
    #win-modal .wm-open { min-height: 78px; }
    .wm-win-title { font-size: 18px; }
  }
  @media (max-width: 900px), (max-height: 560px) {
    #win-modal { --wm-rail: 194px; padding: 8px; }
    #win-modal .wm-box { height: 100%; grid-template-rows: 62px minmax(0, 1fr) 50px; }
    #wm-screens { padding: 10px 6px; }
    #win-modal .wm-screen { padding: 8px; gap: 8px; }
    #wm-grid { padding: 0 6px 10px 10px; }
    .wm-group-head { top: 0; }
    .wm-shortcuts { display: none; }
    #win-modal .wm-open { padding-inline: 8px; gap: 10px; }
    .wm-primary { padding: 0 10px; }
    .wm-feedback-line { padding: 0 14px; }
  }
  @media (max-width: 700px) {
    #win-modal .wm-box { grid-template-columns: minmax(0,1fr); grid-template-rows: 62px 62px minmax(0,1fr) 50px; border-radius: 14px; }
    .wm-head { grid-template-columns: minmax(0,1fr) 44px 44px; padding-right: 4px; }
    #wm-title, .wm-screen-heading, #wm-count, .wm-monitor, .wm-screen-info small, #win-modal .wm-primary svg { display: none; }
    .wm-search { margin: 0 4px 0 8px; padding: 0 8px; gap: 8px; }
    #wm-screens { flex-direction: row; padding: 7px; overflow-x: auto; touch-action: pan-x; border: 0; }
    #win-modal #wm-screens .wm-screen { min-height: 44px; max-width: 180px; gap: 5px; padding: 6px 8px; }
    .wm-screen-info b { font-size: 15px; }
    .wm-screen.current::before { content: ''; background: #82debd; width: 7px; height: 7px; border-radius: 50%; flex: none; }
    #wm-grid { padding: 0 6px 10px; scrollbar-gutter: auto; }
    #win-modal .wm-screen:first-child svg, .wm-screen:first-child .wm-screen-info b span { display: none; }
    .wm-win { padding-right: 0; }
    .wm-app-icon { width: 34px; height: 34px; }
    .wm-win-title { font-size: 16px; }
    .wm-primary { font-size: 14px; padding: 0 8px; }
    .wm-primary span span { display: none; }
    #wm-actions { right: 12px; }
    .wm-foot { grid-template-columns: auto minmax(0,1fr); }
    #win-modal #btn-wm-cage { margin: 0 4px; padding: 0 6px; gap: 6px; }
    #btn-wm-cage span span { display: none; }
    .wm-feedback-line { padding: 0 8px; }
    #wm-status { white-space: normal; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
  }
  #toast.wm-feedback {
    width: max-content;
    max-width: 94vw;
    padding: 9px 16px;
    border-radius: 10px;
    font-size: 15px;
    overflow-wrap: anywhere;
  }
  body:has(#win-modal.open) #toast.wm-feedback { opacity: 0; }

  /* Pinned Apps on Right Quick Dock & Auto Clipboard Sync Pill */
  .qbtn.app-pin {
    position: relative;
  }
  .qbtn.app-pin .app-badge {
    width: 23px;
    height: 23px;
    border-radius: 6px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 14px;
    font-weight: 700;
    color: #fff;
    letter-spacing: 0;
  }
  .qd-apps-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
  .qd-apps-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .qd-app-opt {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 7px 8px;
    min-height: 36px;
    border-radius: 7px;
    border: 1px solid rgba(255, 255, 255, 0.08);
    background: rgba(255, 255, 255, 0.03);
    color: #d4d4dc;
    font: inherit;
    font-size: 14px;
    cursor: pointer;
    text-align: left;
  }
  .qd-app-opt:hover {
    background: rgba(255, 255, 255, 0.09);
    color: #fff;
  }
  .qd-app-opt > span:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .qd-app-opt .sub-mon {
    font-size: 12px;
    color: #b4b4bf;
    margin-left: auto;
    margin-right: 4px;
  }
  /* Application rail. Reserve real canvas space; narrow screens use a drawer. */
  #app-rail, #rail-open, #layout-dialog {
    color: #efeff3; background: #141519; border: 1px solid #303239;
    font-family: inherit; line-height: 1.4; border-radius: 14px;
  }
  #app-rail[hidden], #rail-open[hidden], #app-rail [hidden] { display: none; }
  #app-rail {
    position: fixed; z-index: 49; left: 8px; top: 46px; bottom: 8px; width: 174px;
    padding: 10px; display: flex; flex-direction: column; gap: 8px;
    box-shadow: 0 8px 28px #0004; font-size: 13px; overflow: auto; touch-action: pan-y;
  }
  #app-rail > * { flex: none; }
  #rail-open { position: fixed; left: 0; top: 45%; z-index: 49; padding: 14px 9px; writing-mode: vertical-rl; letter-spacing: .15em; cursor: pointer; border-radius: 0 10px 10px 0; }
  #app-rail button, #layout-dialog button {
    background: #22242a; color: inherit; border: 1px solid transparent; border-radius: 8px;
    min-height: 36px; font: inherit; cursor: pointer; padding: 5px 8px;
  }
  :is(#app-rail,#layout-dialog) button:disabled { opacity: .5; cursor: default; }
  :is(#app-rail,#layout-dialog) button:hover:enabled { background: #32353e; }
  :is(#app-rail,#layout-dialog) button:focus-visible, #rail-open:focus-visible { outline: 2px solid #a7cdff; outline-offset: -2px; }
  .rail-line { display: flex; align-items: center; gap: 4px; }
  .rail-line > :first-child { flex: 1; }
  #rail-modes { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; }
  #rail-modes button[aria-pressed=true], #layout-dialog #layout-confirm { opacity: 1; color: #101b2c; background: #a8d0ff; font-weight: 650; }
  #rail-info { color: #c4c8d2; font-size: 12px; overflow-wrap: anywhere; }
  #rail-info.warn, #app-rail #rail-forget, #rail-recovery-note, #layout-warning { color: #ffd09d; }
  #app-rail #rail-restore { background: #23476e; font-weight: 600; }
  #rail-apps { flex: 1 0 80px; overflow-y: auto; scrollbar-width: thin; overscroll-behavior: contain; touch-action: pan-y; padding: 6px 0; border-block: 1px solid #303239; }
  #rail-apps button { width: 100%; display: flex; text-align: left; align-items: center; gap: 8px; min-height: 48px; background: transparent; padding: 6px; }
  #rail-apps button:hover, #rail-apps [aria-expanded=true] { background: #25272f; }
  #rail-apps [aria-current=true] { background: #263447; box-shadow: inset 3px 0 #a8d0ff; }
  #rail-apps [aria-expanded]::after { content: ''; margin: 0 4px 3px auto; width: 6px; height: 6px; flex: none; border: solid #b1bbca; border-width: 0 1.5px 1.5px 0; transform: rotate(45deg); }
  #rail-apps [aria-expanded=true]::after { transform: rotate(225deg); margin-top: 5px; }
  #rail-apps .rail-icon { display: grid; place-items: center; width: 30px; height: 30px; border-radius: 9px; color: white; font-weight: 650; flex: none; }
  #rail-apps canvas.rail-icon { border-radius: 0; }
  #rail-apps .rail-caption, #rail-apps small { display: block; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  #rail-apps small, #rail-overview small { color: #b1bbca; font-size: 11px; }
  #rail-apps .rail-window { padding-left: 18px; min-height: 42px; border-left: 2px solid #444853; border-radius: 0 8px 8px 0; }
  #rail-apps [draggable=true] { cursor: grab; }
  #hud-monitors button.rail-target { box-shadow: inset 0 0 0 2px #94c9ff; }
  #layout-dialog { position: fixed; margin: auto; width: min(390px, 92vw); max-height: 94dvh; overflow: auto; padding: 22px; font-size: 14px; }
  #layout-dialog::backdrop { background: #000a; }
  #layout-detail { margin: 12px 0 20px; color: #cacdd9; line-height: 1.7; }
  #layout-warning { margin: -6px 0 18px; line-height: 1.6; }
  #layout-dialog #layout-confirm:hover:enabled { background: #c6e0ff; }
  #layout-dialog form { display: flex; gap: 10px; justify-content: flex-end; }
  #layout-dialog button { min-height: 42px; padding: 8px 16px; }
  @media(min-width: 901px) {
    /* The settings panel animates padding. Offset the stage immediately so a
       capture drag started on the first frame keeps its source pixel bounds. */
    body.rail-shown:not(.zen):not(.is-fullscreen) #stage { left: 182px; }
    /* Fixed children of the stage stack below the application rail. */
    body.rail-shown :is(#remote-entry, #remote-hint) { left: 192px; }
  }
  @media(max-width: 900px), (max-height: 500px) {
    #app-rail { width: min(252px, 80vw); top: 8px; z-index: 56; }
    #app-rail button { min-height: 44px; }
  }
</style>
</head>
<body>
<div id="toast" role="status"></div>
<div id="mic-banner" hidden>
  <span id="mic-indicator" role="status" aria-live="assertive"></span>
  <button type="button" class="btn" id="mic-stop">停止共享</button>
</div>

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
  <div class="wm-box" role="dialog" aria-modal="true" aria-labelledby="wm-title" tabindex="-1" onclick="event.stopPropagation()">
    <div class="wm-head">
      <h2 id="wm-title">
        <svg viewBox="0 0 24 24" aria-hidden="true"><rect x="2" y="4" width="15" height="11" rx="2"/><path d="M7 18v1a1 1 0 0 0 1 1h12a2 2 0 0 0 2-2V10a1 1 0 0 0-1-1h-1"/></svg>
        窗口管理
      </h2>
      <label class="wm-search">
        <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10.5" cy="10.5" r="7.5"/><path d="m16 16 5 5"/></svg>
        <input id="wm-filter" type="search" placeholder="搜索窗口标题或应用" aria-label="搜索窗口标题或应用" autocomplete="off" />
        <span id="wm-count" aria-live="polite"></span>
      </label>
      <button class="wm-icon-btn" id="btn-wm-refresh" aria-label="刷新窗口列表" title="刷新窗口列表">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 10a8.2 8.2 0 1 0-.7 6M20 4v6h-6"/></svg>
      </button>
      <button class="wm-icon-btn" id="btn-wm-close" aria-label="关闭窗口管理" title="关闭 (Esc)">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M6 18 18 6"/></svg>
      </button>
    </div>
    <nav id="wm-screens" aria-label="按屏幕筛选，或将窗口拖到目标屏幕"></nav>
    <div id="wm-grid" aria-label="窗口列表" role="region"></div>
    <span id="wm-selection" aria-live="polite"></span>
    <div class="wm-foot">
      <button id="btn-wm-cage" title="开启后，远端新弹窗会自动移至当前查看的屏幕" aria-pressed="false">
        <span>弹窗跟随<span>当前屏</span></span><span class="wm-switch" aria-hidden="true"></span>
      </button>
      <div class="wm-feedback-line">
        <div id="wm-status" role="status" aria-atomic="true"></div>
        <span class="wm-shortcuts"><kbd>↑</kbd><kbd>↓</kbd> 选择　<kbd>Enter</kbd> 聚焦</span>
      </div>
    </div>
    <div id="wm-actions" role="group" aria-label="窗口操作" hidden></div>
  </div>
</div>


<!-- Minimal Clipboard Modal -->
<div class="modal-mask" id="clip-modal" role="dialog" aria-modal="true" aria-label="共享剪贴板">
  <div class="modal-box" onclick="event.stopPropagation()">
    <div class="row">
      <b style="font-size:13px;">共享剪贴板</b>
      <div style="display:flex;align-items:center;gap:6px;">
        <button class="wm-cage-btn" id="btn-clip-autosync" style="height:24px;font-size:11px;padding:0 8px;">
          <span class="dot"></span>
          <span id="clip-autosync-label">自动同步：待确认</span>
        </button>
        <button class="btn" id="btn-clip-pull">读取远端</button>
        <button class="btn" id="btn-clip-close" aria-label="关闭剪贴板">×</button>
      </div>
    </div>
    <span class="sub" role="status" id="clip-status"></span>
    <textarea class="inp" id="clip-textarea" aria-label="手动传输文本" rows="4" style="resize:none;line-height:1.45;" placeholder="粘贴文本并写入远端，或读取远端后复制。打开时暂停自动同步。"></textarea>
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
<div id="drop-mask">松开鼠标上传文件至远端 下载/OmniDesk</div>
<input id="file-picker" type="file" multiple style="display:none;" />

<!-- Single Clean Monochrome Top Bar (Monitor Switcher + FPS + View Controls) -->
<header id="topbar">
  <div id="hud-monitors"></div>
  <span class="sep"></span>
  <span class="stat-text" id="st-stat" title="实时帧率">0 fps</span>
  <button class="tbtn" id="clip-help" style="display:none" aria-haspopup="dialog">剪贴板</button>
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
  <button class="tbtn icon" id="btn-panel" title="设置与插件" aria-controls="panel" aria-expanded="false">
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="18" x2="20" y2="18"/><circle cx="8" cy="6" r="2" fill="currentColor"/><circle cx="16" cy="12" r="2" fill="currentColor"/><circle cx="10" cy="18" r="2" fill="currentColor"/></svg>
  </button>
</header>

<button id="rail-open" hidden aria-controls="app-rail" aria-keyshortcuts="Alt+Shift+D" title="应用栏 · Alt+Shift+D">应用</button>
<aside id="app-rail" hidden aria-label="应用与窗口">
  <div class="rail-line"><strong title="聚焦应用栏 · Alt+Shift+D">应用与窗口</strong><button id="rail-fold" aria-label="收起应用栏" title="收起 · Esc">‹</button></div>
  <div id="rail-modes" role="group" aria-label="窗口模式">
    <button id="rail-multi" aria-pressed="true" title="跟随所选窗口切屏">多屏</button>
    <button id="rail-single" aria-pressed="false" title="收拢到当前屏幕" disabled>单屏</button>
  </div>
  <div id="rail-info" role="status">正在读取窗口…</div>
  <button id="rail-restore" hidden>恢复原布局</button>
  <small id="rail-recovery-note" hidden>请在停止或重启服务前恢复布局。服务退出后记录会丢失。</small>
  <button id="rail-forget" hidden>放弃剩余记录…</button>
  <div id="rail-apps" aria-label="运行中的应用"></div>
  <button id="rail-overview">窗口总览　<small>Alt+W</small></button>
  <div class="rail-line"><button id="rail-tools" aria-controls="qd-picker">工具与固定</button><button id="rail-refresh" aria-label="刷新应用" title="刷新应用">↻</button></div>
</aside>
<dialog id="layout-dialog" aria-labelledby="layout-title" aria-describedby="layout-detail">
  <h3 id="layout-title"></h3><p id="layout-detail"></p>
  <p id="layout-warning" hidden>原布局仅保存在内存中。请在停止或重启服务前先恢复布局。服务正常退出时会尝试恢复，但不保证成功；崩溃或强制结束会丢失恢复记录。</p>
  <form method="dialog"><button value="cancel" autofocus>取消</button><button id="layout-confirm" value="ok">确认收拢</button></form>
</dialog>

<!-- Right-Side Customizable Floating Quick-Action Pod -->
<aside id="quick-dock" aria-label="快捷悬浮栏">
  <div id="qd-grip" title="上下拖动调整悬浮栏位置"></div>
  <div id="qd-items"></div>
  <div class="qd-sep"></div>
  <button class="qmini" id="qd-edit" title="添加或移除快捷操作、固定应用" aria-label="添加或移除快捷操作、固定应用" aria-expanded="false" aria-controls="qd-picker">
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>
    <span>添加</span>
  </button>
  <button class="qmini" id="qd-fold" title="收起快捷悬浮栏" aria-controls="qd-items" aria-expanded="true">
    <svg id="qd-fold-ico" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>
    <span>收起</span>
  </button>
</aside>

<!-- Selector Popover to Choose What Appears in the Right Floating Dock -->
<div id="qd-picker" role="group" aria-label="自定义快捷栏">
  <div class="row">
    <b>自定义快捷栏</b>
    <span class="sub">点击添加或移除</span>
  </div>
  <div class="qd-grid" id="qd-grid"></div>
  <div class="qd-apps-head">
    <b>固定常用应用</b>
    <span class="sub">点图标自动切屏</span>
  </div>
  <div class="qd-apps-list" id="qd-apps-list"></div>
</div>

<!-- Remote Monitor Stage -->
<details id="unsent-ime" hidden>
  <summary>查看未发送的输入</summary>
  <textarea class="inp" readonly autocomplete="off" spellcheck="false" aria-label="未发送的输入（仅本地）"></textarea>
  <button class="btn" type="button">清除</button>
</details>
<main id="stage">
  <button type="button" id="remote-entry" aria-controls="screen">控制远端键盘 · F8 返回本地，再按 F8 发送 F8</button>
  <div id="canvas-frame">
    <canvas id="screen" width="1280" height="720" tabindex="-1" inputmode="none" spellcheck="false" aria-label="远端画面" aria-describedby="remote-hint"></canvas>
    <span id="remote-hint">远端键盘 · F8 返回本地</span>
  </div>
</main>

<!-- Floating Virtual Mouse Joystick Pod (Windows App style) -->
<div id="vmouse-pod" aria-label="虚拟鼠标摇杆">
  <div class="vm-head" id="vm-drag-head">
    <div class="vm-grip">鼠标摇杆</div>
    <button class="vm-btn" id="vm-drag-lock" style="width:38px;height:20px;font-size:10px;" title="按住左键拖拽">拖锁</button>
  </div>
  <div id="vm-stick">
    <div id="vm-puck"></div>
  </div>
  <div class="vm-btns">
    <button class="vm-btn" id="vm-lclick">左键</button>
    <button class="vm-btn" id="vm-rclick">右键</button>
    <button class="vm-btn" id="vm-sup">滚 ↑</button>
    <button class="vm-btn" id="vm-sdown">滚 ↓</button>
  </div>
</div>

<!-- Special Key Strip & Visible Mobile IME Input Bar -->
<div id="key-strip">
  <div class="kstrip-keys">
    <button class="kchip" data-key="Escape">Esc</button>
    <button class="kchip" data-key="Tab">Tab</button>
    <button class="kchip" data-key="Enter">Enter</button>
    <button class="kchip" data-key="Backspace">⌫</button>
    <button class="kchip" data-key="ArrowUp">↑</button>
    <button class="kchip" data-key="ArrowDown">↓</button>
    <button class="kchip" data-key="ArrowLeft">←</button>
    <button class="kchip" data-key="ArrowRight">→</button>
  </div>
  <div class="kstrip-ime-row">
    <input id="mobile-ime" type="text" tabindex="-1" aria-describedby="remote-hint" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" enterkeyhint="send" placeholder="输入文字（支持中英文/语音，回车发送）" />
    <button id="btn-ime-send" type="button">发送</button>
  </div>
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
<aside id="panel" aria-label="设置与插件" inert>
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
    <div class="sub" style="color:var(--fg-2)">新缩略图会应用已开启的打码。切换设置后请刷新预览。</div>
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
        <button class="btn" id="btn-snap-png">原画 PNG</button>
        <button class="btn" id="btn-pick-file">上传文件</button>
        <button class="btn" id="btn-region" style="grid-column:1/-1">区域截图与录制（取自当前画面）</button>
      </div>
      <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:5px;">
        <button class="btn chord-btn" data-chord="alt_tab">Alt+Tab</button>
        <button class="btn chord-btn" data-chord="super">Super</button>
        <button class="btn chord-btn" data-chord="terminal">开终端</button>
      </div>
      <div id="recent-files" style="display:none;flex-direction:column;gap:4px;border-top:1px solid var(--border);padding-top:6px;"></div>
    </div>
    <div class="group" id="mic-panel">
      <div class="row">
        <label for="mic-allow">允许麦克风映射（主机）</label>
        <label class="sw"><input type="checkbox" id="mic-allow" disabled><span class="sw-track"></span></label>
      </div>
      <div class="sub">仅点击开始后共享。远端应用可通过 OmniDesk_Microphone 收听；切屏或离开页面即停止。</div>
      <button class="btn solid" type="button" id="mic-start" disabled>开始共享本机麦克风</button>
      <div class="sub" role="status" id="mic-status">已关闭 · 需要主机配置安全来源</div>
    </div>
    <div class="sub" style="color:var(--fg-2)">请逐屏核对打码范围。默认固定区域按 2560×1440 分辨率换算，并保留原像素范围。已显示或录制的画面不会被追溯打码。</div>
    <div class="group" id="plugin-list"></div>
    <div class="group">
      <div class="row">
        <span>视觉辅助</span>
        <span class="sub" id="dx-state">--</span>
      </div>
      <div class="sub" style="color:var(--fg-2)">画面问答会向模型发送截图。仅已开启的打码区域会被遮挡。</div>
      <input class="inp" id="ai-input" placeholder="输入点击目标或画面问题..." />
      <div style="display:flex;gap:6px;">
        <button class="btn solid" id="btn-dx-act" style="flex:1;">视觉点击</button>
        <button class="btn" id="btn-vlm-ask" style="flex:1;">画面问答</button>
      </div>
      <div class="sub" id="ai-out" style="display:none;white-space:pre-wrap;word-break:break-word;user-select:text;color:var(--fg-2);"></div>
    </div>
  </section>
</aside>
"###,
    include_str!("region.html"),
    r###"
<script>
(() => {
"###,
    include_str!("region-worker.js"),
    include_str!("region-recorder.js"),
    include_str!("region.js"),
    r###"
  const params = new URLSearchParams(location.search);
  const isPopout = params.get('popout') === '1';

  let wasMobile = window.innerWidth <= 900;
  function syncViewport() {
    const mobile = window.innerWidth <= 900;
    document.body.classList.toggle('mobile', mobile);
    if (mobile !== wasMobile && document.body.classList.contains('panel-open')) {
      if (mobile) setPanelOpen(false);
      else isolatePanel(false);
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
  let touchMode = 'direct'; // 'direct' | 'trackpad' | 'joystick'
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

  function showToast(msg, kind = '') {
    const el = document.getElementById('toast');
    if (!el) return;
    const wmFeedback = kind === 'wm-feedback';
    el.textContent = msg;
    el.classList.toggle('wm-feedback', wmFeedback);
    el.classList.toggle('snapshot-notice', kind === 'snapshot');
    el.classList.add('show');
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => el.classList.remove('show'), wmFeedback ? 3000 : 1800);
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
      region.invalidate('画面尺寸变化');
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

  // Optional timing only: no input values, pixels or cross-machine clock subtraction.
  const traceMoves = params.get('moveTiming') === '1';
  const moveTimes = new Map(), frameTimes = new Map(), samples = [];
  let moveId = 0, moveAt = 0, pendingSeq = null;
  if (traceMoves) window.omniMoveTimings = () => samples.map(row => ({ ...row }));
  function remember(map, id, value) {
    if (map.size >= 256) map.delete(map.keys().next().value);
    map.set(id, value);
  }
  function finishTiming(seq) {
    const f = frameTimes.get(seq);
    if (!f || !f.server || f.end == null) return;
    const {id, injectUs, captureWaitUs, captureUs, scanUs, encodeUs, sendUs} = f.server;
    const m = moveTimes.get(id);
    frameTimes.delete(seq);
    if (!m) return;
    moveTimes.delete(id);
    if (samples.length >= 256) samples.shift();
    samples.push({id, seq, dispatchMs: m.sent - m.at, sendToReceiveMs: f.rx - m.sent,
      decodeMs: f.decode, rafWaitMs: f.draw - f.ready, canvasMs: f.end - f.draw,
      inputToCanvasMs: f.end - m.at, injectUs, captureWaitUs, captureUs, scanUs, encodeUs, sendUs});
  }
  function receiveTiming(msg) {
    const f = frameTimes.get(msg.seq);
    if (f) { f.server = msg; finishTiming(msg.seq); }
  }

  let rafPresentId = 0;
  let dirtyBBox = null;
  let dirtySmallRects = [];

  function presentPendingCanvas() {
    rafPresentId = 0;
    if (!imgData) return;
    const timing = traceMoves && frameTimes.get(pendingSeq);
    if (timing) timing.draw = performance.now();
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
    if (timing) {
      timing.end = performance.now();
      finishTiming(pendingSeq);
      pendingSeq = null;
    }
    if (dirtyBBox) region.present(imgData, dirtyBBox);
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
    if (traceMoves) {
      // Earlier deltas still apply, but only the last frame is submitted as such.
      if (pendingSeq !== null) frameTimes.delete(pendingSeq);
      pendingSeq = pktSeq;
      remember(frameTimes, pktSeq, {rx: t0, decode: lastDecMs, ready: performance.now()});
    }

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
  const fastMove = params.get('fastMove') === '1';
  let moveRafId = 0, moveTimer = null, lastMoveSent = -Infinity;
  let moveDirty = false;
  let heldButtonsMask = 0;
  const heldKeys = new Map();
  let shiftSoloCandidate = false, lastShiftUpTs = 0;
  let enterKey = null;

  function releaseKeyboard() {
    enterKey = null;
    if (heldKeys.size && ws && ws.readyState === 1) {
      if (fastMove) flushPendingMove();
      for (const [key, code] of heldKeys) {
        ws.send(JSON.stringify({ type: 'key', key, code, pressed: false }));
      }
    }
    heldKeys.clear();
    physicalKeys.clear();
    shiftSoloCandidate = false;
    lastShiftUpTs = 0;
    if (composition && document.activeElement === composition.field) {
      // A window blur, visibility change or socket replacement may leave the
      // field focused. Clearing it turns a late IME commit into plain insertText.
      composition.socket = null;
    } else {
      composition = null;
    }
    commitEcho = null;
  }

  function releaseAllInputs() {
    if (fastMove) {
      flushPendingMove();
      lastMoveSent = -Infinity;
    }
    if (ws && ws.readyState === 1) {
      for (let btn = 1; btn <= 3; btn++) {
        if (heldButtonsMask & (1 << btn)) {
          inputDv.setUint8(0, 2);
          inputDv.setUint8(1, btn);
          inputDv.setUint8(2, 0);
          ws.send(inputBuf);
        }
      }
    }
    heldButtonsMask = 0;
    releaseKeyboard();
  }

  window.addEventListener('blur', releaseAllInputs);
  canvas.addEventListener('blur', releaseKeyboard);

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
    updateRailMode();
    const wrap = document.getElementById('hud-monitors');
    const signature = JSON.stringify(monitors.map(({monitor:m}) => [m.id,m.name,m.width,m.height]));
    if (wrap.dataset.signature === signature) {
      monitors.forEach(({ monitor: m }, idx) => {
        const btn = wrap.children[idx];
        if (btn) btn.classList.toggle('active', m.id === currentMon);
      });
      return;
    }
    wrap.dataset.signature = signature;
    wrap.innerHTML = '';
    for (const { monitor: m } of monitors) {
      const btn = document.createElement('button');
      btn.className = 'mbtn' + (m.id === currentMon ? ' active' : '');
      btn.dataset.monId = String(m.id);
      btn.innerHTML = `<span class="m-full">${escapeHtml(m.name)}</span><span class="m-short">${m.id + 1}</span>`;
      btn.title = `${m.name} (${m.width}×${m.height})`;
      btn.onclick = () => connectStream(m.id);
      bindRailTarget(btn, m);
      wrap.appendChild(btn);
    }
  }

  function endStreamInputs() {
    curtain.disconnect();
    // A suspended RAF can outlive the old socket. Never replay it on a new monitor.
    // releaseAllInputs only sends releases while the old socket is writable.
    clipSync.pause();
    releaseAllInputs();
    unsent?.discard();
    cancelScheduledMove();
    moveDirty = false;
    if (traceMoves) { moveTimes.clear(); frameTimes.clear(); pendingSeq = null; }
  }

  // Keep the owning view and screen selection across stream reconnects.
  let railLayout = {mode:'multi'};
  let viewId = '';
  function connectStream(monId) {
    if (railLayout.mode === 'single' && railLayout.owner && monId !== railLayout.monitor_id) {
      showToast('请先恢复原布局，再切换屏幕');
      monId = railLayout.monitor_id;
      if (ws && ws.readyState < 2 && currentMon === monId) return;
    }
    endStreamInputs();
    region.invalidate('切换画面');
    if (rafPresentId) cancelAnimationFrame(rafPresentId);
    rafPresentId = 0;
    dirtyBBox = null;
    dirtySmallRects = [];
    imgData = imgU32 = null;
    if (reconnectTimer) { clearTimeout(reconnectTimer); reconnectTimer = null; }
    currentMon = monId;
    renderHudMonitors();
    renderDisplayPane();
    const topbarEl = document.getElementById('topbar');
    topbarEl.classList.add('offline');

    if (ws) {
      mic.stop();
      const old = ws;
      ws = null;
      try { old.close(); } catch (_) {}
    }

    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const qMode = qualityTier === 2 ? 'lossless' : (qualityTier === 3 ? 'lowbw' : 'adaptive');
    const timingQuery = traceMoves ? '&moveTiming=1' : '';
    const sock = new WebSocket(`${proto}//${location.host}/ws/stream/${monId}?quality=${qMode}${timingQuery}&view=${encodeURIComponent(viewId)}`);
    sock.binaryType = 'arraybuffer';
    ws = sock;

    sock.onopen = () => {
      if (ws !== sock) return;
      reconnectDelay = 700;
      topbarEl.classList.remove('offline');
      curtain.refresh();
      clipSync.resume();
    };
    sock.onclose = () => {
      if (ws !== sock) return;
      endStreamInputs();
      region.invalidate('连接已断开');
      mic.stop('桌面连接已断开');
      topbarEl.classList.add('offline');
      if (isAuthenticated) {
        reconnectTimer = setTimeout(() => connectStream(currentMon), reconnectDelay);
        reconnectDelay = Math.min(2500, Math.round(reconnectDelay * 1.4));
      }
    };
    sock.onmessage = (ev) => {
      if (ws !== sock) return;
      if (ev.data instanceof ArrayBuffer) {
        handleBinaryPacket(ev.data);
      } else if (typeof ev.data === 'string') {
        try {
          const msg = JSON.parse(ev.data);
          if (traceMoves && msg.event === 'move_timing') receiveTiming(msg);
          if (msg.event === 'mic_ticket' && ws === sock) mic.ticket(msg.ticket);
          else if (msg.event === 'ime_status' && msg.ime) applyImeState(msg.ime);
          else if (msg.event === 'stream_telemetry') serverRttMs = msg.rtt_ms || 0;
        } catch (_) {}
      }
    };
    const mInfo = monitors.find(x => x.monitor.id === monId);
    document.title = mInfo ? `OmniDesk · ${mInfo.monitor.name}` : 'OmniDesk';
  }

  function cancelScheduledMove() {
    if (moveTimer !== null) { clearTimeout(moveTimer); moveTimer = null; }
    if (moveRafId) { cancelAnimationFrame(moveRafId); moveRafId = 0; }
  }

  function flushPendingMove() {
    cancelScheduledMove();
    if (!moveDirty) return;
    moveDirty = false;
    if (!ws || ws.readyState !== 1) return;
    inputDv.setUint8(0, 1);
    inputDv.setUint16(2, currentMon, true);
    inputDv.setInt32(4, vcurX, true);
    inputDv.setInt32(8, vcurY, true);
    if (fastMove) lastMoveSent = performance.now();
    if (traceMoves) {
      const packet = new Uint8Array(20);
      packet.set(new Uint8Array(inputBuf));
      moveId = (moveId + 1) >>> 0 || 1;
      new DataView(packet.buffer).setUint32(16, moveId, true);
      remember(moveTimes, moveId, {at: moveAt, sent: performance.now()});
      ws.send(packet.buffer);
    } else ws.send(inputBuf);
  }

  function sendMove(x, y) {
    if (region.blocked()) return;
    if (traceMoves) moveAt = performance.now();
    vcurX = Math.max(0, Math.min(canvas.width - 1, Math.round(x)));
    vcurY = Math.max(0, Math.min(canvas.height - 1, Math.round(y)));
    updateVirtualCursorDom();
    moveDirty = true;
    if (!fastMove) {
      if (!moveRafId) moveRafId = requestAnimationFrame(flushPendingMove);
      return;
    }
    // Leading edge plus one latest-position trailing send. Never queue a burst.
    const wait = 16 - (performance.now() - lastMoveSent);
    if (wait <= 0) flushPendingMove();
    else if (moveTimer === null) moveTimer = setTimeout(flushPendingMove, Math.ceil(wait));
  }

  function sendButton(btn, pressed) {
    if (region.blocked()) return;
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
    if (region.blocked()) return;
    if ((dx === 0 && dy === 0) || !ws || ws.readyState !== 1) return;
    if (fastMove) flushPendingMove();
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
    if (fastMove) flushPendingMove();
    ws.send(JSON.stringify({ type: 'key', key: keyName, code, pressed: true }));
    ws.send(JSON.stringify({ type: 'key', key: keyName, code, pressed: false }));
  }

  const region = createRegionCapture({
    canvas, showToast, fullScreenPng: triggerSnapshotDownload,
    allowed: () => isAuthenticated && ws?.readyState === 1 && pluginEnabledMap['capture.lossless_snapshot'] === true,
    releaseInput() {
      // Retire pending clipboard reads and paste chords before selection or review.
      clipSync.pause();
      cancelScheduledMove();
      moveDirty = false;
      clearTimeout(longPressTimer);
      totalTravel = 999;
      shiftSoloCandidate = false;
      lastShiftUpTs = 0;
      resetStick();
      vmDragLocked = false;
      vmDragLockBtn.classList.remove('active');
      releaseAllInputs();
    },
    closeTools() {
      setKeyStripOpen(false);
      setPanelOpen(false);
      setQuickPickerOpen(false);
    }
  });

  window.addEventListener('keydown', (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    commitEcho = null;
    if (layoutDialog.open) return;
    if (e.key === 'F8' && !e.altKey && !e.ctrlKey && !e.shiftKey && !e.metaKey &&
        (e.target === canvas || e.target === ime) && !composition?.socket && !heldKeys.has('F8')) {
      e.preventDefault();
      e.stopPropagation();
      if (!e.repeat) {
        releaseAllInputs();
        if (e.target === ime) setKeyStripOpen(false);
        document.getElementById('remote-entry').focus({preventScroll:true});
      }
      return;
    }
    if (isAuthenticated && !panel.hasAttribute('aria-modal') && !winModal.classList.contains('open') && e.altKey && e.shiftKey && e.code === 'KeyD') {
      e.preventDefault();
      e.stopPropagation();
      if (!e.repeat) showRail(!rail.contains(document.activeElement));
      return;
    }
    if (rail.contains(e.target) && e.key === 'Escape') {
      e.preventDefault();
      if (expandedApp) {
        const key = expandedApp;
        expandedApp = null;
        drawApps();
        [...railApps.children].find(b => b.dataset.group === key)?.focus();
      } else showRail(false);
      return;
    }
    if (e.key === 'Escape') {
      const qdp = document.getElementById('qd-picker');
      if (qdp && qdp.classList.contains('open')) {
        e.preventDefault();
        e.stopPropagation();
        setQuickPickerOpen(false);
        document.getElementById('qd-edit').focus();
        return;
      }
      const wm = document.getElementById('win-modal');
      if (wm && wm.classList.contains('open')) {
        if (e.isComposing) return;
        e.preventDefault();
        if (!wmActions.hidden) closeWmActions();
        else if (wmDragWindow) clearWmDrag();
        else closeWindowManager();
        return;
      }
      const cp = document.getElementById('clip-modal');
      if (cp.classList.contains('open')) {
        e.preventDefault();
        clipSync.close();
        return;
      }
      if (e.target.closest?.('#panel') && !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey) {
        e.preventDefault();
        setPanelOpen(false);
        return;
      }
    }
    const tag = (document.activeElement && document.activeElement.tagName) || '';
    const inField = (tag === 'INPUT' || tag === 'TEXTAREA') && document.activeElement.id !== 'mobile-ime';

    if ((!inField || document.activeElement === wmFilter) && e.altKey && !e.metaKey && !e.ctrlKey && e.code === 'KeyW') {
      e.preventDefault();
      e.stopPropagation();
      if (!e.repeat) toggleWindowManager();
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
      if (e.key === 'Shift' && !e.repeat && !e.metaKey && !e.ctrlKey && !e.altKey && !heldKeys.has('Shift')) {
        shiftSoloCandidate = e.target;
      } else if (e.key !== 'Shift' || !e.repeat) {
        shiftSoloCandidate = false;
      }
    }
  }, true);

  window.addEventListener('keyup', (e) => {
    if (enterKey && e.target !== entry && physicalKey(e) === enterKey.id) enterKey = null;
    // A redirected keyup may never reach the canvas. Don't consume local field events.
    if (e.target !== canvas && !clipSync.keyUp(e)) releaseKey(e);
    const tag = (document.activeElement && document.activeElement.tagName) || '';
    const inField = (tag === 'INPUT' || tag === 'TEXTAREA') && document.activeElement.id !== 'mobile-ime';
    if (e.key === 'Shift' && shiftSoloCandidate) {
      const sameTarget = shiftSoloCandidate === e.target;
      shiftSoloCandidate = false;
      if (inField || !sameTarget) {
        lastShiftUpTs = 0;
        return;
      }
      const now = performance.now();
      if (lastShiftUpTs && now - lastShiftUpTs <= 300) {
        lastShiftUpTs = 0;
        toggleRemoteIme();
      } else {
        lastShiftUpTs = now;
      }
    }
  }, true);

  canvas.addEventListener('keydown', (e) => {
    if (!ws || ws.readyState !== 1) return;
    e.stopPropagation?.();
    // Let the browser finish IME/dead-key composition; never forward its preedit.
    if (e.isComposing || e.keyCode === 229 || e.key === 'Process' || e.key === 'Dead' ||
        e.key === 'Unidentified' || composition?.socket) return;
    if (clipSync.keyDown(e)) return;
    e.preventDefault();
    if (e.altKey && !e.metaKey && !e.ctrlKey && e.code === 'Space') return;
    pressKey(e);
  });

  canvas.addEventListener('keyup', (e) => {
    if (!ws || ws.readyState !== 1) return;
    if (clipSync.keyUp(e) || releaseKey(e)) e.preventDefault();
  });

  // Physical key -> original wire key. The label can change before keyup (Shift+A -> a).
  const physicalKeys = new Map();
  let composition = null, commitEcho = null, unsent = null;

  function physicalKey(e) {
    return e.code && e.code !== 'Unidentified' ? e.code :
      `${e.location || 0}:${e.keyCode || e.key.toLowerCase()}`;
  }

  function pressKey(e) {
    const id = physicalKey(e);
    const previous = physicalKeys.get(id);
    if (previous === undefined && e.repeat) return; // stale repeat after blur/reconnect
    if (previous === null || (previous === undefined && !e.ctrlKey && !e.metaKey && !e.altKey &&
        /[^\x00-\x7f]/u.test(e.key))) {
      physicalKeys.set(id, null); // Unicode text has no wire keyup.
      sendImeText(e.key);
      return;
    }
    const key = previous ?? e.key;
    physicalKeys.set(id, key);
    if (previous === undefined && heldKeys.has(key)) return;
    const code = heldKeys.get(key) ?? (e.keyCode || 0);
    if (fastMove) flushPendingMove();
    heldKeys.set(key, code);
    ws.send(JSON.stringify({ type: 'key', key, code, pressed: true }));
  }

  function releaseKey(e) {
    const id = physicalKey(e);
    // Tab can move focus here between a local keydown and its keyup.
    if (!physicalKeys.has(id)) return false;
    const key = physicalKeys.get(id);
    physicalKeys.delete(id);
    if (key === null) return true;
    // Two physical Controls share a single remote hold.
    for (const other of physicalKeys.values()) if (other === key) return true;
    const code = heldKeys.get(key);
    heldKeys.delete(key);
    if (code !== undefined && ws?.readyState === 1) {
      if (fastMove) flushPendingMove();
      ws.send(JSON.stringify({ type: 'key', key, code, pressed: false }));
    }
    return true;
  }

  // Mobile Soft Keyboard Bridge & IME Input Bar
  const ime = document.getElementById('mobile-ime');
  const keyStrip = document.getElementById('key-strip');
  const imeSendBtn = document.getElementById('btn-ime-send');

  function sendImeText(raw) {
    if (!raw || !ws || ws.readyState !== 1 || document.hidden || region.blocked()) return;
    if (fastMove) flushPendingMove();
    ws.send(JSON.stringify({ type: 'text', text: raw }));
  }

  function syncKeyStripPosition() {
    if (!keyStrip.classList.contains('open')) return;
    const vv = window.visualViewport;
    if (vv) {
      const kbdH = Math.max(0, window.innerHeight - vv.height - vv.offsetTop);
      keyStrip.style.bottom = kbdH > 40 ? `${Math.round(kbdH + 8)}px` : 'calc(52px + env(safe-area-inset-bottom, 0px))';
    }
  }
  if (window.visualViewport) {
    window.visualViewport.addEventListener('resize', syncKeyStripPosition);
    window.visualViewport.addEventListener('scroll', syncKeyStripPosition);
  }

  function setKeyStripOpen(open) {
    keyStrip.classList.toggle('open', open);
    document.getElementById('btn-kbd').classList.toggle('active', open);
    if (open) {
      ime.value = '';
      syncKeyStripPosition();
      ime.focus();
    } else {
      ime.blur();
    }
  }
  document.getElementById('btn-kbd').onclick = () => setKeyStripOpen(!keyStrip.classList.contains('open'));

  // A canvas isn't an editable field. EditContext supplies native desktop IME
  // commits without moving focus to a hidden input or intercepting pointer events.
  function bindText(target, field, editContext = false) {
    // EditContext sends the final textupdate *before* compositionend with no
    // isComposing flag. Ignore it even if teardown already retired the commit.
    let editing = false, beforeEdit = false;
    const commit = text => {
      if (!text || document.activeElement !== field) return;
      if (field === canvas && clipSync.defer(() => sendImeText(text))) return;
      sendImeText(text);
    };
    const interrupted = text => {
      if (document.activeElement !== field) return;
      showToast('上次输入已中断，未发送');
      // A replacement preedit can arrive without a new compositionstart. Keep
      // the ambiguous commit recoverable locally; never requeue it on a socket.
      if (!text || ws?.readyState !== 1 || document.hidden || region.blocked()) return;
      const notice = document.getElementById('unsent-ime');
      const draft = notice.querySelector('textarea');
      notice.open = false;
      notice.hidden = false;
      draft.value = text;
      const discard = () => {
        draft.value = '';
        notice.open = false;
        notice.hidden = true;
        unsent = null;
      };
      unsent = { field, draft, discard };
      notice.querySelector('button').onclick = discard;
    };
    const clear = () => {
      if (field === ime) ime.value = '';
      if (editContext) {
        target.updateText(0, target.text.length, '');
        target.updateSelection(0, 0);
      }
    };
    target.addEventListener('compositionstart', () => {
      editing = true;
      beforeEdit = false;
      composition = { target, field, socket: ws?.readyState === 1 ? ws : null };
      commitEcho = null;
    });
    target.addEventListener('compositionend', e => {
      editing = false;
      const active = composition?.target === target ? composition : null;
      if (active) composition = null;
      const text = e.data ?? (field === ime ? ime.value : '');
      clear();
      if (!text) return;
      if (!editContext) commitEcho = { target, text, at: performance.now() };
      if (active?.socket && active.socket === ws) commit(text);
      else if (active) interrupted(text);
    });
    // A separate native edit can repeat the exact same character immediately.
    // A trailing input without a new edit still uses the matching-echo guard.
    const independentEdit = e => ['insertText','insertReplacementText','insertFromPaste'].includes(e.inputType);
    if (!editContext) target.addEventListener('beforeinput', e => {
      beforeEdit = !e.isComposing && independentEdit(e);
      if (beforeEdit) commitEcho = null;
    });
    target.addEventListener(editContext ? 'textupdate' : 'input', e => {
      const separate = beforeEdit;
      beforeEdit = false;
      if ((editContext && editing) || e.isComposing) return;
      if (composition?.target === target) {
        // Plain typing can append to the retired preedit ("ni" + "a"). Only
        // the independent insertion belongs to the new stream, never the prefix.
        if (composition.socket || (!separate && (field !== ime || !independentEdit(e)))) return;
        composition = null;
        editing = false;
        const draft = field === ime ? ime.value : e.data;
        clear();
        if (e.data) commit(e.data);
        else interrupted(draft); // No reliable delta; never send the retired field value.
        return;
      }
      const text = editContext ? e.text : (field === ime ? ime.value : e.data);
      clear();
      const echo = commitEcho;
      commitEcho = null;
      if (!editContext && !separate) {
        // compositionend owns the commit. Tagged updates (even after a newer
        // composition) aren't standalone insertions and must not replay it.
        if (e.inputType === 'insertCompositionText' || e.inputType === 'insertFromComposition') return;
        // Chromium exposes unsupported input types as ''. Only match one bare
        // echo while the exact interrupted text is still recoverable locally.
        if (!e.inputType && unsent?.field === field && unsent.draft.value === text) {
          unsent.field = null;
          return;
        }
      }
      if (echo?.target === target && text === echo.text && performance.now() - echo.at < 50) return;
      commit(text);
    });
  }
  bindText(ime, ime);
  bindText(canvas, canvas);
  ime.addEventListener('blur', () => {
    if (document.activeElement === ime) return; // window blur, not a change of field
    if (composition?.target === ime) {
      composition = null;
      ime.value = '';
    }
    commitEcho = null;
  });
  if (window.EditContext && 'editContext' in canvas) {
    const context = new EditContext();
    canvas.editContext = context;
    bindText(context, canvas, true);
  }
  ime.addEventListener('keydown', (e) => {
    if (composition?.target === ime || e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      if (ime.value) {
        sendImeText(ime.value);
        ime.value = '';
      } else {
        sendKeyTap('Enter', 13);
      }
      return;
    }
    if (e.key === 'Backspace' && ime.value === '') {
      e.preventDefault();
      sendKeyTap('Backspace', 8);
      return;
    }
    if (e.key === 'Escape' || e.key === 'Tab') {
      e.preventDefault();
      sendKeyTap(e.key, e.keyCode || 0);
    }
  });
  imeSendBtn.addEventListener('pointerdown', (e) => e.preventDefault());
  imeSendBtn.onclick = () => {
    if (composition?.target === ime) return;
    if (ime.value) {
      sendImeText(ime.value);
      ime.value = '';
    }
    ime.focus();
  };
  for (const chip of document.querySelectorAll('.kchip')) {
    chip.addEventListener('pointerdown', (e) => e.preventDefault());
    chip.onclick = () => { sendKeyTap(chip.dataset.key); ime.focus(); };
  }

  // Mobile Touch & Virtual Mouse Joystick Controls
  const vmousePod = document.getElementById('vmouse-pod');
  const vmStick = document.getElementById('vm-stick');
  const vmPuck = document.getElementById('vm-puck');
  const vmDragLockBtn = document.getElementById('vm-drag-lock');
  let vmDragLocked = false;
  let stickVecX = 0, stickVecY = 0, stickActive = false, stickRaf = 0;

  function stepJoystick() {
    if (!stickActive || (stickVecX === 0 && stickVecY === 0)) {
      stickRaf = 0;
      return;
    }
    const mag = Math.hypot(stickVecX, stickVecY);
    if (mag > 0.08) {
      const speed = Math.pow(mag, 1.45) * 16;
      const nx = Math.max(0, Math.min(canvas.width - 1, vcurX + (stickVecX / mag) * speed));
      const ny = Math.max(0, Math.min(canvas.height - 1, vcurY + (stickVecY / mag) * speed));
      sendMove(nx, ny);
    }
    stickRaf = requestAnimationFrame(stepJoystick);
  }

  function updateStickFromTouch(clientX, clientY) {
    const r = vmStick.getBoundingClientRect();
    const cx = r.left + r.width * 0.5;
    const cy = r.top + r.height * 0.5;
    const maxR = r.width * 0.5 - 16;
    let dx = clientX - cx;
    let dy = clientY - cy;
    const dist = Math.hypot(dx, dy);
    if (dist > maxR) {
      dx = (dx / dist) * maxR;
      dy = (dy / dist) * maxR;
    }
    vmPuck.style.transform = `translate3d(${dx.toFixed(1)}px, ${dy.toFixed(1)}px, 0)`;
    stickVecX = dx / Math.max(1, maxR);
    stickVecY = dy / Math.max(1, maxR);
    if (!stickRaf && stickActive) stickRaf = requestAnimationFrame(stepJoystick);
  }

  function resetStick() {
    stickActive = false;
    stickVecX = 0;
    stickVecY = 0;
    vmPuck.style.transform = 'translate3d(0, 0, 0)';
    if (stickRaf) { cancelAnimationFrame(stickRaf); stickRaf = 0; }
  }

  vmStick.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    e.stopPropagation();
    try { vmStick.setPointerCapture(e.pointerId); } catch (_) {}
    stickActive = true;
    updateStickFromTouch(e.clientX, e.clientY);
  });
  vmStick.addEventListener('pointermove', (e) => {
    if (!stickActive) return;
    e.preventDefault();
    updateStickFromTouch(e.clientX, e.clientY);
  });
  vmStick.addEventListener('pointerup', resetStick);
  vmStick.addEventListener('pointercancel', resetStick);

  // Draggable Virtual Mouse Pod Header
  (function initVmPodDrag() {
    const head = document.getElementById('vm-drag-head');
    let dragging = false, sx = 0, sy = 0, origLeft = 0, origTop = 0;
    head.addEventListener('pointerdown', (e) => {
      if (e.target && e.target.id === 'vm-drag-lock') return;
      e.preventDefault();
      dragging = true;
      try { head.setPointerCapture(e.pointerId); } catch (_) {}
      const r = vmousePod.getBoundingClientRect();
      origLeft = r.left;
      origTop = r.top;
      sx = e.clientX;
      sy = e.clientY;
      vmousePod.style.right = 'auto';
      vmousePod.style.bottom = 'auto';
      vmousePod.style.left = `${origLeft}px`;
      vmousePod.style.top = `${origTop}px`;
    });
    head.addEventListener('pointermove', (e) => {
      if (!dragging) return;
      const nx = Math.max(6, Math.min(window.innerWidth - vmousePod.offsetWidth - 6, origLeft + (e.clientX - sx)));
      const ny = Math.max(6, Math.min(window.innerHeight - vmousePod.offsetHeight - 6, origTop + (e.clientY - sy)));
      vmousePod.style.left = `${nx}px`;
      vmousePod.style.top = `${ny}px`;
    });
    const endDrag = () => { dragging = false; };
    head.addEventListener('pointerup', endDrag);
    head.addEventListener('pointercancel', endDrag);
  })();

  document.getElementById('vm-lclick').onclick = () => {
    if (vmDragLocked) {
      vmDragLocked = false;
      vmDragLockBtn.classList.remove('active');
    }
    sendButton(1, true);
    sendButton(1, false);
  };
  document.getElementById('vm-rclick').onclick = () => { sendButton(2, true); sendButton(2, false); };
  document.getElementById('vm-sup').onclick = () => sendScrollTicks(0, 2);
  document.getElementById('vm-sdown').onclick = () => sendScrollTicks(0, -2);
  vmDragLockBtn.onclick = () => {
    vmDragLocked = !vmDragLocked;
    vmDragLockBtn.classList.toggle('active', vmDragLocked);
    sendButton(1, vmDragLocked);
    showToast(vmDragLocked ? '左键拖拽已锁定，摇杆可拖选/移窗' : '已释放左键拖拽');
  };

  function setTouchMode(nextMode) {
    if (vmDragLocked && nextMode !== 'joystick') {
      vmDragLocked = false;
      vmDragLockBtn.classList.remove('active');
      sendButton(1, false);
    }
    touchMode = nextMode;
    trackpadMode = (touchMode !== 'direct');
    const mobBtn = document.getElementById('btn-touch-mode');
    if (mobBtn) {
      mobBtn.textContent = touchMode === 'joystick' ? '摇杆' : (touchMode === 'trackpad' ? '触控板' : '直触');
      mobBtn.classList.toggle('active', touchMode !== 'direct');
    }
    vmousePod.classList.toggle('open', touchMode === 'joystick');
    updateVirtualCursorDom();
    renderQuickDock();
  }

  function toggleTouchTrackpadMode() {
    const next = touchMode === 'direct' ? 'trackpad' : (touchMode === 'trackpad' ? 'joystick' : 'direct');
    setTouchMode(next);
    const msg = next === 'joystick'
      ? '已切至摇杆鼠标模式（可拖动浮窗）'
      : (next === 'trackpad' ? '已切至虚拟触控板模式' : '已切至直触点击模式');
    showToast(msg);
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
  const wmStatus = document.getElementById('wm-status');
  const wmCount = document.getElementById('wm-count');
  const wmRefresh = document.getElementById('btn-wm-refresh');
  const btnWmCage = document.getElementById('btn-wm-cage');
  let wmState = { monitors: [], windows: [], cage_enabled: false, active_remote_monitor: null };
  let wmDragWindow = null;
  let wmRevision = 0;

  function updateWmCageUi() {
    const on = !!pluginEnabledMap['window.remote_screen_cage'];
    btnWmCage.classList.toggle('on', on);
    btnWmCage.setAttribute('aria-pressed', String(on));
    btnWmCage.disabled = railLayout.mode !== 'multi';
    btnWmCage.title = btnWmCage.disabled ? '布局恢复前暂停弹窗跟随' : '开启后，远端新弹窗会自动移至当前查看的屏幕';
  }

  function escapeHtml(s) {
    return String(s || '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }

  const wmScreens = document.getElementById('wm-screens');
  const wmActions = document.getElementById('wm-actions');
  let wmScope = null;
  let wmChosen = null;
  let wmMenuTrigger = null;
  const wmColors = ['#7faaff', '#ad92ef', '#65ceb7', '#f0ad72'];

  function wmIcon(path) {
    return `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${path}"/></svg>`;
  }

  function wmAppIcon(w) {
    const name = w.app_class || '';
    const kinds = [
      [/edge|chrome|chromium|firefox|browser/i, '#73dace', 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M3 12h18M12 3q-8 9 0 18 8-9 0-18'],
      [/code|cursor|idea|sublime/i, '#8abaff', 'm7 7-5 5 5 5m10-10 5 5-5 5M14 4l-4 16'],
      [/terminal|kitty|shell|alacritty|konsole/i, '#bca5ff', 'm5 6 6 6-6 6m8 0h6'],
      [/files|nautilus|thunar|dolphin/i, '#f2c076', 'M3 6a1 1 0 0 1 1-1h6l2 2h8a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1ZM3 10h18'],
      [/notes|editor|writer|office|gedit|obsidian/i, '#9bdc9e', 'M6 3h9l4 4v14H5V3ZM9 9h3m-3 4h6m-6 4h4'],
      [/image|blender|inkscape|gimp|design/i, '#f6a5bb', 'M3 5h18v14H3zM3 17l5-5 4 4 4-5 5 6M9 9h.1'],
    ];
    const [, color, path] = kinds.find(([pattern]) => pattern.test(name)) || [null, '#a5c4ef'];
    const [initial = '?'] = (name || w.title || '').trim();
    return `<span class="wm-app-icon" aria-hidden="true" style="--app-color:${color};--app-bg:${color}20">
      ${path ? wmIcon(path) : escapeHtml(initial.toUpperCase())}</span>`;
  }

  function setWmStatus(message = wmState.monitors.length > 1 ? '拖到目标屏幕或点「···」移动' : '点「···」固定或关闭窗口', kind = '') {
    if (!kind && railLayout.mode !== 'multi') message = '恢复原布局后可跨屏移动和跟随弹窗';
    wmStatus.textContent = message;
    wmStatus.title = message;
    wmStatus.dataset.kind = kind;
  }

  function chooseWmRow(row) {
    if (row === wmChosen) return;
    wmChosen?.classList.remove('chosen');
    wmChosen = row;
    row?.classList.add('chosen');
  }

  function visibleWmRows() {
    return [...wmGrid.querySelectorAll('.wm-group:not([hidden]) .wm-win:not([hidden])')];
  }

  // Only the result list changes size. Every physical screen remains a drop target.
  function filterWindowManager(reset = true) {
    const q = wmFilter.value.trim().toLowerCase();
    const all = wmScreens.firstElementChild;
    if (!all) return;
    let total = 0, shown = 0;
    for (const group of wmGrid.querySelectorAll('.wm-group')) {
      const id = Number(group.dataset.monId);
      const screen = wmScreens.querySelector(`[data-mon-id="${id}"]`);
      const inScope = wmScope === null || wmScope === id;
      let count = 0;
      for (const row of group.querySelectorAll('.wm-win')) {
        row.hidden = !row.dataset.search.includes(q);
        if (!row.hidden) count++;
      }
      total += count;
      if (inScope) shown += count;
      group.hidden = !inScope || (wmScope === null && !count);
      group.querySelector('.wm-empty').hidden = !!count || !!q;
      screen.setAttribute('aria-pressed', String(wmScope === id));
      screen.querySelector('.wm-screen-count').textContent = count;
    }
    all.setAttribute('aria-pressed', String(wmScope === null));
    all.querySelector('.wm-screen-count').textContent = total;
    wmCount.textContent = q ? `${shown} 个结果` : '';
    const empty = document.getElementById('wm-no-results');
    empty.hidden = shown > 0 || (!q && wmScope !== null);
    if (!empty.hidden) {
      const elsewhere = wmScope !== null && total > 0;
      const reload = !wmState.monitors.length || !q;
      empty.querySelector('strong').textContent = !wmState.monitors.length ? '未检测到屏幕' : !q ? '暂无窗口' :
        (elsewhere ? '此屏幕没有匹配的窗口' : '没有找到匹配的窗口');
      const button = empty.querySelector('button');
      button.textContent = reload ? '重新加载' : (elsewhere ? `查看全部 ${total} 个结果` : '清除搜索');
      button.onclick = () => {
        if (reload) { wmRefresh.focus(); wmRefresh.click(); return; }
        if (elsewhere) wmScope = null;
        else wmFilter.value = '';
        filterWindowManager();
        wmFilter.focus();
      };
    }
    document.getElementById('wm-selection').textContent = '';
    const visible = visibleWmRows();
    if (reset || !visible.includes(wmChosen)) chooseWmRow(visible[0] || null);
    if (reset) {
      wmGrid.scrollTop = 0;
      if (!wmRefresh.disabled) setWmStatus();
    }
  }

  function closeWmActions(restore = true) {
    wmActions.hidden = true;
    wmMenuTrigger?.setAttribute('aria-expanded', 'false');
    if (restore) wmMenuTrigger?.focus({ preventScroll: true });
    wmMenuTrigger = null;
  }

  function openWmActions(trigger, w, mon, mons) {
    if (wmRefresh.disabled) return;
    if (trigger === wmMenuTrigger) { closeWmActions(); return; }
    closeWmActions(false);
    chooseWmRow(trigger.closest('.wm-win'));
    wmMenuTrigger = trigger;
    trigger.setAttribute('aria-expanded', 'true');
    const pinned = (quickDockPrefs.pinned_apps || []).some(a => a.app_class?.toLowerCase() === w.app_class?.toLowerCase());
    const details = [w.app_class, `${w.width}×${w.height}`, w.is_maximized && '最大化', w.is_dialog && '弹窗', w.is_minimized && '最小化'];
    const destinations = railLayout.mode === 'multi' ? mons.filter(m => m.id !== mon.id) : [];
    wmActions.innerHTML = `
      <div class="wm-action-head">
        <div class="wm-details">${escapeHtml(w.title || w.app_class || '未命名窗口')}
          <small>${escapeHtml(details.filter(Boolean).join(' · '))}</small>
        </div>
        <button class="wm-icon-btn" data-act="dismiss" aria-label="收起操作菜单">${wmIcon('m6 6 12 12M6 18 18 6')}</button>
      </div>
      ${destinations.length ? `<div class="wm-targets"><span>移动到</span>${destinations.map(m => `
        <button data-act="${m.id === currentMon ? 'pull' : 'move'}" data-target="${m.id}" aria-label="移动到 ${escapeHtml(m.name)}${m.id === currentMon ? '（当前查看）' : ''}">
          <span class="wm-action-dot" style="--screen-color:${wmColors[mons.indexOf(m) % wmColors.length]}"></span>
          <span class="wm-action-label">${escapeHtml(m.name)}</span>${m.id === currentMon ? '当前查看' : ''}
        </button>`).join('')}</div>` : ''}
      ${w.app_class ? `<button data-act="pin" aria-pressed="${pinned}">${wmIcon('m8 4 12 12m-9-9 4-4 6 6-4 4m-8-7-4 6 7 7 6-4M9 16l-6 6')}
        ${pinned ? '从悬浮栏取消固定' : '固定到悬浮栏'}</button>` : ''}
      <button data-act="close">${wmIcon('m6 6 12 12M6 18 18 6')}关闭窗口</button>`;
    wmActions.onclick = e => {
      const btn = e.target.closest('button');
      if (!btn) return;
      closeWmActions();
      if (btn.dataset.act === 'dismiss') return;
      if (btn.dataset.act === 'pin') togglePinnedApp(w.app_class, shortAppLabel(w.app_class, w.title), '');
      else if (btn.dataset.act === 'close') runWindowAction(w, 'close', mon);
      else runWindowAction(w, 'move', mons.find(m => m.id === Number(btn.dataset.target)));
    };
    wmActions.hidden = false;
    wmActions.scrollTop = 0;
    placeWmActions();
    (wmActions.querySelector('[data-target]') || wmActions.querySelector('button')).focus();
  }

  function placeWmActions() {
    if (!wmMenuTrigger) return;
    const box = wmActions.parentElement.getBoundingClientRect();
    const anchor = wmMenuTrigger.getBoundingClientRect();
    const maxTop = box.height - wmActions.offsetHeight - 12;
    wmActions.style.top = `${Math.max(12, Math.min(maxTop, anchor.bottom - box.top + 4))}px`;
  }
  window.addEventListener('resize', placeWmActions);

  function clearWmDrag() {
    if (!wmDragWindow) return;
    wmDragWindow = null;
    winModal.classList.remove('moving');
    winModal.querySelectorAll('.dragging, .drag-over, .origin').forEach(el => el.classList.remove('dragging', 'drag-over', 'origin'));
    setWmStatus();
  }

  function makeWmTarget(el, mon) {
    el.ondragover = e => {
      if (!wmDragWindow || wmDragWindow.monitor_id === mon.id) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = 'move';
      if (!el.classList.contains('drag-over')) {
        el.classList.add('drag-over');
        setWmStatus(`松开鼠标，移至 ${mon.name}`, 'drag');
      }
    };
    el.ondragleave = e => {
      if (!wmDragWindow || el.contains(e.relatedTarget)) return;
      el.classList.remove('drag-over');
      if (!winModal.querySelector('.drag-over')) setWmStatus('拖到高亮屏幕，松开即可移动', 'drag');
    };
    el.ondrop = e => {
      if (!wmDragWindow) return;
      e.preventDefault();
      const w = wmDragWindow;
      clearWmDrag();
      if (w.monitor_id !== mon.id) runWindowAction(w, 'move', mon);
    };
  }

  function createWmRow(w, mon, mons) {
    const title = w.title || w.app_class || '未命名窗口';
    const row = document.createElement('div');
    row.className = 'wm-win';
    row.dataset.winId = String(w.id);
    row.dataset.search = `${w.title || ''}\n${w.app_class || ''}`.toLowerCase();
    const tags = [w.app_class, w.is_dialog && '弹窗', w.is_minimized && '已最小化'].filter(Boolean);
    row.innerHTML = `
      <button class="wm-open wm-op" data-act="focus" title="${escapeHtml(title)}" aria-label="聚焦窗口：${escapeHtml(title)}">
        ${wmAppIcon(w)}
        <span class="wm-window-text">
          <span class="wm-win-title">${escapeHtml(title)}</span>
          <span class="wm-sub">${escapeHtml(tags.join(' · '))}${w.is_active ? `<em>${tags.length ? ' · ' : ''}正在使用</em>` : ''}</span>
        </span>
        <span class="wm-primary" aria-hidden="true"><span>聚焦<span>窗口</span></span>${wmIcon('M20 5v8H4m5-5-5 5 5 5')}</span>
      </button>
      <button class="wm-icon-btn wm-more wm-op" aria-label="更多操作：${escapeHtml(title)}" aria-expanded="false" aria-controls="wm-actions" title="移动、固定或关闭">
        <svg viewBox="0 0 24 24" aria-hidden="true" style="fill:currentColor;stroke:none"><circle cx="5" cy="12" r="1.9"/><circle cx="12" cy="12" r="1.9"/><circle cx="19" cy="12" r="1.9"/></svg>
      </button>`;
    const open = row.querySelector('.wm-open');
    const more = row.querySelector('.wm-more');
    open.onclick = () => runWindowAction(w, 'activate', mon);
    more.onclick = () => openWmActions(more, w, mon, mons);
    row.oncontextmenu = e => { e.preventDefault(); more.click(); };
    row.onfocusin = () => chooseWmRow(row);
    row.onpointermove = e => {
      if (e.pointerType === 'mouse' && !e.buttons && wmActions.hidden && !wmDragWindow &&
          !document.activeElement.matches('.wm-op:focus-visible')) chooseWmRow(row);
    };
    row.draggable = railLayout.mode === 'multi' && mons.length > 1;
    if (railLayout.mode !== 'multi') more.title = '固定或关闭';
    row.ondragstart = e => {
      if (!row.draggable || wmRefresh.disabled || !wmActions.hidden) { e.preventDefault(); return; }
      wmDragWindow = w;
      e.dataTransfer.setData('text/plain', String(w.id));
      e.dataTransfer.effectAllowed = 'move';
      row.classList.add('dragging');
      wmScreens.querySelector(`[data-mon-id="${mon.id}"]`).classList.add('origin');
      winModal.classList.add('moving');
      setWmStatus('拖到高亮屏幕，松开即可移动', 'drag');
    };
    row.ondragend = clearWmDrag;
    return row;
  }

  function renderWindowManager() {
    updateWmCageUi();
    clearWmDrag();
    closeWmActions(false);
    const mons = [...wmState.monitors].sort((a, b) => (a.y - b.y) || (a.x - b.x));
    const multi = railLayout.mode === 'multi';
    wmScreens.setAttribute('aria-label', multi ? '按屏幕筛选，或将窗口拖到目标屏幕' : '按屏幕筛选');
    if (!mons.some(m => m.id === wmScope)) wmScope = null;
    const scroll = wmGrid.scrollTop;
    const selected = wmChosen?.dataset.winId;
    wmScreens.innerHTML = `
      <button class="wm-screen">${wmIcon('M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z')}
        <span class="wm-screen-info"><b>全部<span>窗口</span></b></span><span class="wm-screen-count"></span>
      </button><div class="wm-screen-heading">显示器</div>`;
    wmGrid.replaceChildren();
    for (const [i, mon] of mons.entries()) {
      const current = mon.id === currentMon;
      const screen = document.createElement('button');
      screen.className = 'wm-screen' + (current ? ' current' : '');
      screen.title = `${mon.name} · ${mon.width}×${mon.height}${current ? ' · 当前查看' : ''}`;
      screen.innerHTML = `
        <span class="wm-monitor" aria-hidden="true"></span>
        <span class="wm-screen-info"><b>${escapeHtml(mon.name)}</b>
          <small>${current ? '当前查看' : `${mon.width} × ${mon.height}`}</small>
        </span><span class="wm-screen-count"></span>`;
      wmScreens.appendChild(screen);
      const group = document.createElement('section');
      group.className = 'wm-group';
      group.setAttribute('aria-label', mon.name);
      group.innerHTML = `
        <div class="wm-group-head">
          <h3 class="wm-mon-label" title="${escapeHtml(mon.name)}">${escapeHtml(mon.name)}</h3>
          <button class="wm-view" aria-label="查看屏幕 ${escapeHtml(mon.name)}">查看屏幕 ${wmIcon('M6 18 18 6M6 6h12v12')}</button>
        </div>
        <div class="wm-empty"><strong>此屏幕暂无窗口</strong><span>在全部窗口中，将窗口拖到此屏幕。</span><button>查看全部窗口</button></div>`;
      group.querySelector('.wm-empty span').hidden = !multi;
      group.querySelector('.wm-view').disabled = !current && railLayout.mode === 'single' && railLayout.owner;
      group.querySelector('.wm-empty button').onclick = () => {
        wmScreens.firstElementChild.focus();
        wmScreens.firstElementChild.click();
      };
      group.querySelector('.wm-view').onclick = () => {
        if (mon.id !== currentMon) connectStream(mon.id);
        returnToMonitor();
      };
      for (const el of [screen, group]) {
        el.dataset.monId = String(mon.id);
        el.style.setProperty('--screen-color', wmColors[i % wmColors.length]);
        if (multi) makeWmTarget(el, mon);
      }
      for (const w of wmState.windows) {
        if (w.monitor_id === mon.id) group.appendChild(createWmRow(w, mon, mons));
      }
      wmGrid.appendChild(group);
    }
    wmGrid.insertAdjacentHTML('beforeend', `<div id="wm-no-results" class="wm-empty" hidden>
      ${wmIcon('M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0m-2 6 6 6')}<strong></strong><button></button></div>`);
    chooseWmRow(wmGrid.querySelector(`[data-win-id="${selected}"]`));
    filterWindowManager(false);
    wmGrid.scrollTop = scroll;
  }

  wmScreens.onclick = e => {
    const screen = e.target.closest('button');
    if (!screen) return;
    wmScope = screen.dataset.monId == null ? null : Number(screen.dataset.monId);
    filterWindowManager();
  };

  // A newer refresh, action or dismissal supersedes any outstanding response.
  async function refreshWindowManager(revision = ++wmRevision) {
    if (!wmRefresh.disabled) setWmStatus('正在刷新窗口列表…', 'busy');
    try {
      const r = await readRailWindows();
      if (revision !== wmRevision) return false;
      if (!r?.ok) {
        setWmStatus(`刷新失败：${r?.error || '请重试'}`, 'error');
        return false;
      }
      wmState = { ...r, monitors: r.monitors || [], windows: r.windows || [] };
      acceptRailData(wmState);
      pluginEnabledMap['window.remote_screen_cage'] = !!r.cage_enabled;
      renderQuickDock();
      renderWindowManager();
      setWmStatus();
      return true;
    } catch (_) {
      if (revision === wmRevision) setWmStatus('无法刷新窗口列表，请重试', 'error');
      return false;
    }
  }

  function setWmBusy(winId) {
    const busy = winId != null;
    wmRefresh.disabled = busy;
    for (const row of wmGrid.querySelectorAll('.wm-win')) {
      row.draggable = !busy && railLayout.mode === 'multi' && wmState.monitors.length > 1;
      row.setAttribute('aria-busy', String(busy && row.dataset.winId === String(winId)));
    }
    wmGrid.querySelectorAll('.wm-op').forEach(control => { control.disabled = busy; });
  }

  async function runWindowAction(w, action, target) {
    if (wmRefresh.disabled) return;
    if (action === 'move' && railLayout.mode !== 'multi') return;
    const revision = ++wmRevision;
    const trigger = document.activeElement;
    const scope = wmScope;
    const verb = { move: '移动', activate: '聚焦', close: '关闭' }[action];
    const title = w.title || w.app_class || '未命名窗口';
    const body = { window_id: w.id };
    if (action === 'move') Object.assign(body, { monitor_id: target.id, activate: true });
    const dialog = winModal.querySelector('.wm-box');
    if (trigger.matches('.wm-op') || trigger === document.body) dialog.focus({ preventScroll: true });
    setWmBusy(w.id);
    setWmStatus(`正在${verb}${action === 'move' ? '至' : ' · '}${target.name}：${title}`, 'busy');
    try {
      const r = await fetch(`/api/windows/${action}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body)
      }).then(x => x.json());
      if (revision !== wmRevision) return;
      if (!r?.ok) {
        setWmStatus(`${verb}失败：${r?.error || title}`, 'error');
        return;
      }
      if (action === 'activate') {
        if (target.id !== currentMon) connectStream(target.id);
        returnToMonitor();
        showToast(`已聚焦 · ${target.name}：${title.length > 48 ? title.slice(0, 48) + '…' : title}`, 'wm-feedback');
        return;
      }

      // Let the desktop apply the request before checking the actual grouping.
      await new Promise(resolve => setTimeout(resolve, action === 'move' ? 140 : 180));
      if (revision !== wmRevision || !(await refreshWindowManager(revision))) return;
      if (action === 'close') {
        setWmStatus(`已发送关闭请求：${title}`, 'success');
        return;
      }
      const moved = wmState.windows.find(item => item.id === w.id);
      if (moved?.monitor_id !== target.id) {
        setWmStatus(`尚未确认移至 ${target.name}，请刷新查看：${title}`, 'error');
        return;
      }
      setWmStatus(`已移至 ${target.name}：${title}`, 'success');
      if (wmScope !== null && wmScope === scope) {
        wmScope = target.id;
        filterWindowManager(false);
        wmScreens.querySelector('[aria-pressed="true"]').scrollIntoView({ block: 'nearest', inline: 'nearest' });
      }
      const row = wmGrid.querySelector(`[data-win-id="${w.id}"]`);
      if (row && !row.closest('[hidden]')) {
        chooseWmRow(row);
        row.scrollIntoView({ block: 'nearest' });
        row.classList.add('arrived');
        setTimeout(() => row.classList.remove('arrived'), 2600);
      }
    } catch (_) {
      if (revision === wmRevision) setWmStatus(`${verb}失败，请刷新后重试：${title}`, 'error');
    } finally {
      if (revision === wmRevision) {
        setWmBusy(null);
        // Disabling or replacing the clicked control can leave focus on the page underneath.
        if (document.activeElement === document.body || document.activeElement === dialog) {
          const next = trigger.isConnected && trigger.matches('.wm-op') && !trigger.closest('[hidden]')
            ? trigger : wmChosen?.querySelector('.wm-open');
          (next || wmRefresh).focus();
        }
      }
    }
  }

  function returnToMonitor() {
    if (panel.hasAttribute('aria-modal')) setPanelOpen(false);
    wmReturn = null;
    closeWindowManager();
  }

  function closeWindowManager() {
    ++wmRevision;
    closeWmActions(false);
    clearWmDrag();
    setWmBusy(null);
    winModal.classList.remove('open');
    qdItemsEl.querySelector('[data-item="win_mgr"]')?.classList.remove('active');
    restoreInputFocus(wmReturn);
    wmReturn = null;
  }

  function restoreInputFocus(invoker) {
    if (!invoker || invoker === document.body || invoker === canvas) return canvas.focus();
    if (invoker.isConnected && !invoker.closest('[inert]')) invoker.focus();
    if (document.activeElement !== invoker) document.getElementById('remote-entry').focus();
  }

  let wmReturn = null;
  function openWindowManager() {
    wmReturn = document.activeElement;
    releaseAllInputs();
    setQuickPickerOpen(false);
    wmScope = null;
    chooseWmRow(null);
    winModal.classList.add('open');
    filterWindowManager();
    if (matchMedia('(pointer: coarse)').matches) wmRefresh.focus();
    else wmFilter.select();
    refreshWindowManager();
  }

  function toggleWindowManager() {
    if (winModal.classList.contains('open')) {
      closeWindowManager();
    } else {
      openWindowManager();
    }
  }

  document.getElementById('btn-win-mgr').onclick = openWindowManager;
  winModal.onclick = closeWindowManager;
  // Dismiss the popover without also activating the window underneath it.
  winModal.addEventListener('click', e => {
    if (wmActions.hidden || wmActions.contains(e.target) || e.target.closest('.wm-more')) return;
    const dismissOnly = !!e.target.closest('.wm-open') || e.target === winModal;
    closeWmActions(dismissOnly);
    if (dismissOnly) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, true);
  winModal.addEventListener('keydown', e => {
    if (e.isComposing || e.altKey || e.ctrlKey || e.metaKey) return;
    const inMenu = !wmActions.hidden;
    if (!inMenu && (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) &&
        (e.target === wmFilter || e.target.closest('.wm-win'))) {
      e.preventDefault();
      wmChosen?.querySelector('.wm-more').click();
      return;
    }
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (inMenu && step) {
      e.preventDefault();
      const actions = [...wmActions.querySelectorAll('button')];
      actions[(actions.indexOf(e.target) + step + actions.length) % actions.length].focus();
      return;
    }
    const fromScreen = e.target.closest('.wm-screen');
    if (!inMenu && step && (fromScreen || e.target === wmFilter || e.target.closest('.wm-win'))) {
      e.preventDefault();
      const rows = visibleWmRows();
      if (!rows.length || wmRefresh.disabled) return;
      const index = fromScreen ? (step > 0 ? 0 : rows.length - 1)
        : (rows.indexOf(wmChosen) + step + rows.length) % rows.length;
      const row = rows[index];
      chooseWmRow(row);
      row.scrollIntoView({ block: 'nearest' });
      if (e.target === wmFilter) {
        document.getElementById('wm-selection').textContent = `${index + 1} / ${rows.length} · ${row.querySelector('.wm-win-title').textContent}`;
      } else row.querySelector('.wm-open').focus();
      return;
    }
    if (e.target === wmFilter && e.key === 'Enter') {
      e.preventDefault();
      if (!e.repeat) wmChosen?.querySelector('.wm-open').click();
      return;
    }
    if (e.key !== 'Tab') return;
    const controls = (inMenu ? wmActions : winModal).querySelectorAll(':is(button, input):enabled:not([hidden] *)');
    const first = controls[0], last = controls[controls.length - 1];
    if (e.target.matches('.wm-box') || e.target === (e.shiftKey ? first : last)) {
      e.preventDefault();
      (e.shiftKey ? last : first).focus();
    }
  });
  document.getElementById('btn-wm-close').onclick = closeWindowManager;
  wmRefresh.onclick = () => refreshWindowManager();
  wmFilter.oninput = () => filterWindowManager();
  btnWmCage.onclick = async () => {
    await togglePluginById(
      'window.remote_screen_cage',
      '已开启：新弹窗将自动锁定在当前查看的屏幕',
      '已关闭弹窗锁定当前屏'
    );
    updateWmCageUi();
  };

  // Clipboard sharing. Never persist contents or put them in feedback.
  const clipSync = (() => {
    const AUTO = 'clipboard.auto_sync', BRIDGE = 'input.clipboard_bridge';
    const byId = id => document.getElementById(id);
    const modal = byId('clip-modal'), area = byId('clip-textarea');
    const help = byId('clip-help'), status = byId('clip-status'), toggleBtn = byId('btn-clip-autosync');
    const isSetting = id => id === AUTO || id === BRIDGE;
    const opened = () => modal.classList.contains('open');
    const bridge = () => isAuthenticated && !switching && pluginEnabledMap[BRIDGE] === true;
    const enabled = () => bridge() && pluginEnabledMap[AUTO] === true;
    const active = () => enabled() && !opened() && !region.blocked() &&
      !document.hidden && document.hasFocus() && ws?.readyState === 1;
    const cancelled = Symbol('cancelled');
    let generation = 0, settingsVersion = 0, switching = false, controller;
    let queue = Promise.resolve(), queued = 0, baseline = null, full = true;
    let readBlocked = false, writeBlocked = false, draft = 0;
    let target = 0, barrier = null;
    const intercepted = new Set();
    const permissionDenied = error => ['NotAllowedError', 'SecurityError'].includes(error?.name);

    function feedback(message = '') {
      if (message && help.title !== message && !opened()) showToast(message);
      help.title = message;
      help.style.display = message ? 'inline-flex' : 'none';
      status.textContent = message || '手动传输 · 关闭后恢复已启用的自动同步';
    }

    function pause(forget = false) {
      generation++;
      target++;
      barrier = null;
      intercepted.clear();
      controller?.abort();
      full = true;
      if (forget) {
        baseline = null;
        area.value = '';
        draft++;
        feedback();
      }
    }

    function updateSwitch() {
      const on = pluginEnabledMap[AUTO];
      toggleBtn.disabled = switching;
      toggleBtn.classList.toggle('on', on === true);
      toggleBtn.setAttribute('aria-pressed', String(on === true));
      byId('clip-autosync-label').textContent = '自动同步：' + (switching || on == null ? '待确认' : on ? '开' : '关');
      if (on && pluginEnabledMap[BRIDGE] === false) feedback('剪贴板桥接已关闭，请检查插件设置');
    }

    function applyPlugin(p, version) {
      if (!isSetting(p.id)) {
        pluginEnabledMap[p.id] = !!p.enabled;
        return;
      }
      if (switching || version !== settingsVersion) return;
      if (pluginEnabledMap[p.id] !== !!p.enabled) pause(true);
      pluginEnabledMap[p.id] = !!p.enabled;
      updateSwitch();
    }

    async function request(url, body, signal) {
      const timeout = new AbortController();
      const stop = () => timeout.abort();
      const timer = setTimeout(stop, 10000);
      signal?.addEventListener('abort', stop);
      try {
        const res = await fetch(url, {
          signal: timeout.signal, cache: 'no-store',
          ...(body ? {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(body)} : {})
        });
        const data = await res.json().catch(() => null);
        if (timeout.signal.aborted) throw cancelled;
        return {ok: res.ok && data?.ok === true, code: res.status, data};
      } finally {
        clearTimeout(timer);
        signal?.removeEventListener('abort', stop);
      }
    }

    async function setPlugin(id, next) {
      if (switching || !isAuthenticated) return;
      switching = true;
      settingsVersion++;
      pause(true);
      updateSwitch();
      try {
        const r = await request(`/api/plugins/${encodeURIComponent(id)}/toggle`, {enabled: next});
        if (!r.ok || r.data.enabled !== next) throw cancelled;
        pluginEnabledMap[id] = next;
        showToast(`${id === AUTO ? '剪贴板自动同步' : '剪贴板桥接'}已${next ? '开启' : '关闭'}`);
      } catch (_) {
        pluginEnabledMap[id] = undefined;
        feedback('开关状态未确认，已暂停。请在插件设置中重新确认');
      } finally {
        switching = false;
        settingsVersion++;
        updateSwitch();
        renderQuickDock();
        if (enabled()) resume();
      }
    }
    const toggle = () => setPlugin(AUTO, pluginEnabledMap[AUTO] !== true);

    // Only one transaction at a time. A retired socket, blur, dialog or switch change
    // invalidates both the active transaction and any paste queued behind it.
    function enqueue(automatic, work) {
      const ticket = generation;
      const valid = () => ticket === generation && (automatic ? active() : bridge() && opened() && !region.blocked());
      const check = () => { if (!valid()) throw cancelled; };
      const api = async (query, body) => {
        check();
        const {ok, code, data} = await request('/api/clipboard' + query, body, controller.signal);
        check();
        if (code === 401 || code === 403 || (automatic && data?.auto_sync === false)) {
          settingsVersion++;
          pause(true);
          if (code === 401 || data?.bridge === false || (code === 403 && !data?.bridge)) pluginEnabledMap[BRIDGE] = false;
          if (data?.auto_sync === false) pluginEnabledMap[AUTO] = false;
          updateSwitch();
          renderQuickDock();
          feedback(code === 401 ? '请重新登录后再同步' : '剪贴板共享已暂停，请检查插件设置');
          throw cancelled;
        }
        if (!ok || (body && data.synced_os !== true)) {
          if (code === 409) full = true;
          throw data?.error || '剪贴板操作未确认，请重试';
        }
        if (automatic && (data.auto_sync !== true || !Number.isSafeInteger(data.seq) || !data.epoch)) {
          throw '无法确认共享状态，请检查服务版本';
        }
        return data;
      };
      queued++;
      queue = queue.then(async () => {
        try {
          check();
          controller = new AbortController();
          await work(api, check);
        } catch (error) {
          if (valid()) feedback(typeof error === 'string' ? error : '剪贴板请求失败，未确认同步');
        } finally {
          controller = null;
          queued--;
        }
      });
      return queue;
    }

    // A browser permission prompt can outlive a connection. Retire a blocked read
    // without replaying the result when the user returns to another screen.
    async function readLocal(signal) {
      let timer, cancel;
      const stop = new Promise((_, reject) => {
        cancel = () => reject(cancelled);
        signal.addEventListener('abort', cancel);
        timer = setTimeout(() => reject({name: 'TimeoutError'}), 10000);
      });
      try {
        return await Promise.race([navigator.clipboard.readText(), stop]);
      } finally {
        clearTimeout(timer);
        signal.removeEventListener('abort', cancel);
      }
    }

    // Compare values, not wall clocks. Browser text APIs can convert CRLF on Windows.
    // Preserve the original bytes on the wire, including empty strings and whitespace.
    const same = (a, b) => a === b || a.replace(/\r\n/g, '\n') === b.replace(/\r\n/g, '\n');
    async function reconcile(api, check, paste) {
      const prior = baseline;
      const query = full || !prior ? '?since=0' : `?since=${prior.seq}&epoch=${encodeURIComponent(prior.epoch)}`;
      const r = await api(query);
      check();
      if (prior && prior.epoch === r.epoch && r.seq < prior.seq) throw '远端版本已过期';
      const remote = r.changed === false && prior?.epoch === r.epoch && prior.seq === r.seq ? prior.remote : r.text;
      if (typeof remote !== 'string') throw '无法读取远端文本';
      let local = paste?.text;
      if (typeof local !== 'string') {
        try {
          local = await readLocal(controller.signal);
        } catch (error) {
          check();
          // An outstanding read prompt must not be reopened on every poll.
          readBlocked = permissionDenied(error) || error?.name === 'TimeoutError';
          throw readBlocked ? '无法读取本地剪贴板，请使用手动粘贴' : '读取本地剪贴板失败，将重试';
        }
      }
      check();
      if (typeof local !== 'string') throw '无法读取本地文本';
      if (paste && !paste.current()) throw '输入目标变化，粘贴已取消';
      const snapshot = {local, remote, epoch: r.epoch, seq: r.seq};
      full = false;
      if (same(local, remote)) {
        baseline = snapshot;
      } else {
        const localChanged = prior && !same(local, prior.local);
        const remoteChanged = prior && !same(remote, prior.remote);
        if (!paste && (!prior || (!localChanged && !remoteChanged))) {
          // No ordering information at first contact: don't clobber either clipboard.
          baseline = snapshot;
          feedback('两端内容不同，下次复制后同步，或手动选择方向');
          return;
        }
        if (localChanged && remoteChanged) throw '两端都有新内容，请在剪贴板中手动选择方向';
        if (remoteChanged) {
          if (writeBlocked) throw '本地写入受限，请手动复制远端文本';
          try {
            await navigator.clipboard.writeText(remote);
          } catch (error) {
            check();
            // A transient failure (including timeout) leaves the baseline intact.
            // Reconcile fresh values on the next poll instead of replaying this text.
            writeBlocked = permissionDenied(error) || !navigator.clipboard?.writeText;
            throw writeBlocked ? '本地写入受限，请手动复制远端文本' : '写入本地剪贴板失败，将重试';
          }
          check();
          baseline = {...snapshot, local: remote};
        } else {
          const saved = await api('', {text: local, automatic: true, type_into_focus: false,
            base: {epoch: r.epoch, seq: r.seq}});
          check();
          if (saved.epoch !== r.epoch || saved.seq < r.seq) throw '远端版本变化，写入未确认';
          baseline = {local, remote: local, epoch: saved.epoch, seq: saved.seq};
        }
      }
      if (paste && !paste.current()) throw '输入目标变化，粘贴已取消';
      feedback();
      if (paste) paste.send();
    }

    function tick() {
      if (!active() || queued || readBlocked) return;
      if (!navigator.clipboard?.readText) {
        feedback('浏览器不支持自动读取，请打开剪贴板手动传输');
        return;
      }
      return enqueue(true, reconcile);
    }
    function resume() {
      full = true;
      readBlocked = writeBlocked = false;
      return tick();
    }
    setInterval(tick, 900);
    window.addEventListener('blur', () => { intercepted.clear(); pause(); });
    window.addEventListener('focus', resume);
    document.addEventListener('visibilitychange', () => document.hidden ? pause() : resume());

    // Hold V (or Shift+Insert), not the modifier keyups. Recreate any released
    // modifiers only for the tap, through the existing remote key mapping path.
    function pasteChord(e, text) {
      const socket = ws, destination = target;
      const after = [];
      barrier = after;
      const current = () => socket === ws && destination === target && document.activeElement === canvas;
      const send = () => {
        const missing = [['Control',17,e.ctrlKey], ['Meta',91,e.metaKey], ['Shift',16,e.shiftKey]]
          .filter(([key,,wanted]) => wanted && !heldKeys.has(key));
        const key = ([key,code], pressed) => socket.send(JSON.stringify({type:'key', key, code, pressed}));
        for (const mod of missing) key(mod, true);
        sendKeyTap(e.key, e.keyCode || (e.code === 'Insert' ? 45 : 86));
        for (const mod of missing.reverse()) key(mod, false);
        // In particular, Enter typed immediately after paste must not run first.
        // Use the same physical-key and Unicode paths as immediate input.
        for (const forward of after) forward();
      };
      return enqueue(true, (api, check) => reconcile(api, check, {text, current, send}))
        .finally(() => { if (barrier === after) barrier = null; });
    }
    function cancelPaste() {
      target++;
      barrier = null;
    }
    function defer(forward) {
      if (!barrier || !active()) return false;
      if (barrier.length >= 128) {
        cancelPaste();
        feedback('粘贴等待时间过长，已取消后续按键');
      } else {
        barrier.push(forward);
      }
      return true;
    }
    function keyDown(e) {
      const shortcut = !e.altKey && (((e.ctrlKey || e.metaKey) && e.code === 'KeyV') ||
        (e.shiftKey && !e.ctrlKey && !e.metaKey && e.code === 'Insert'));
      if (!shortcut && e.key !== 'Escape' && defer(() => pressKey(e))) {
        e.preventDefault();
        return true;
      }
      if (!shortcut || !active()) {
        // A capture dialog may have consumed the previous shortcut's keyup.
        intercepted.delete(e.code);
        cancelPaste();
        return false;
      }
      intercepted.add(e.code);
      if (!navigator.clipboard?.readText || readBlocked) {
        // Let a native paste event supply text if the browser permits it.
        feedback('自动读取受限，若无法粘贴请打开剪贴板');
        return true;
      }
      e.preventDefault();
      if (!e.repeat) pasteChord(e);
      return true;
    }
    function keyUp(e) {
      if (physicalKeys.has(physicalKey(e))) return false;
      if (intercepted.delete(e.code)) return true;
      return defer(() => releaseKey(e));
    }
    canvas.addEventListener('pointerdown', cancelPaste);
    canvas.addEventListener('blur', cancelPaste);
    canvas.addEventListener('paste', e => {
      if (!active() || !e.clipboardData?.types?.includes('text/plain')) return;
      e.preventDefault();
      pasteChord({key:'v', code:'KeyV', ctrlKey:true}, e.clipboardData.getData('text/plain'));
    });

    // Manual operations are explicit, bridge-only and isolated from the automatic cursor.
    let clipReturn = null;
    function open() {
      clipReturn = document.activeElement;
      pause();
      releaseAllInputs();
      updateSwitch();
      modal.classList.add('open');
      area.focus();
    }
    function close() {
      pause();
      modal.classList.remove('open');
      area.value = '';
      draft++;
      feedback();
      if (clipReturn && clipReturn !== canvas) restoreInputFocus(clipReturn);
      else canvas.focus();
      clipReturn = null;
      resume();
    }
    function manual(work) {
      if (!bridge()) return feedback('请先确认剪贴板桥接已开启');
      return enqueue(false, work);
    }
    area.oninput = () => { draft++; };
    byId('btn-clip-pull').onclick = () => {
      const before = draft;
      return manual(async (api, check) => {
        const r = await api('');
        check();
        if (before !== draft) return;
        if (typeof r.text !== 'string') throw '远端未返回文本';
        area.value = r.text;
        feedback('已读取远端文本，点击复制写入本地');
      });
    };
    byId('btn-clip-copy').onclick = () => {
      const text = area.value;
      return manual(async (_, check) => {
        try { await navigator.clipboard.writeText(text); }
        catch (_) {
          check();
          area.focus();
          area.select();
          throw '浏览器未确认写入，请使用系统复制';
        }
        check();
        feedback('已复制到本地');
      });
    };
    function submit(type) {
      const text = area.value;
      if (type && !text) return feedback('请先输入文本');
      return manual(async (api, check) => {
        await api('', {text, type_into_focus: type});
        check();
        feedback(type ? '剪贴板已写入，已发送输入请求' : '已确认写入远端剪贴板');
      });
    }
    byId('btn-clip-push').onclick = () => submit(false);
    byId('btn-clip-type').onclick = () => submit(true);
    toggleBtn.onclick = toggle;
    modal.onclick = byId('btn-clip-close').onclick = close;
    help.onclick = byId('btn-clip-mob').onclick = open;
    return {open, close, pause, resume, keyDown, keyUp, defer, enabled,
      toggle, setPlugin, applyPlugin, isSetting, version: () => settingsVersion};
  })();

  // Top Bar & Side Panel Controls
  const entry = document.getElementById('remote-entry');
  entry.onclick = () => {
    if (ws?.readyState !== 1) return showToast('请等待远端连接');
    canvas.focus({preventScroll:true});
  };
  entry.onblur = () => { enterKey = null; };
  entry.onkeydown = e => {
    if (!e.repeat) enterKey = null;
    if (!['Enter',' ','F8'].includes(e.key)) return;
    // A button's native click can precede keyup, even for modified Enter.
    e.preventDefault();
    if (e.repeat || e.isComposing || e.keyCode === 229 || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (ws?.readyState !== 1) return showToast('请等待远端连接');
    enterKey = {id:physicalKey(e), key:e.key, socket:ws};
  };
  entry.onkeyup = e => {
    if (e.key === ' ') e.preventDefault();
    if (!enterKey || enterKey.id !== physicalKey(e)) return;
    const pressed = enterKey;
    enterKey = null;
    if (e.key !== pressed.key || document.activeElement !== entry || e.isComposing ||
        e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault();
    if (pressed.socket !== ws || ws?.readyState !== 1) return showToast('请等待远端连接');
    entry.click();
    if (e.key === 'F8' && document.activeElement === canvas) sendKeyTap('F8',119);
  };

  const panel = document.getElementById('panel');
  const panelButton = document.getElementById('btn-panel');
  function isolatePanel(modal) {
    for (const id of ['topbar','zen-pill','quick-dock','qd-picker','stage','vmouse-pod',
                      'key-strip','touch-bar','unsent-ime','rail-open','app-rail']) document.getElementById(id).inert = modal;
    if (modal) {
      panel.setAttribute('role','dialog');
      panel.setAttribute('aria-modal','true');
    } else {
      panel.removeAttribute('role');
      panel.removeAttribute('aria-modal');
    }
  }
  panel.addEventListener('keydown', e => {
    if (e.key !== 'Tab' || !panel.hasAttribute('aria-modal')) return;
    const stops = [...panel.querySelectorAll('button:enabled,input:enabled,select:enabled,a[href]')]
      .filter(el => el.tabIndex >= 0 && el.getClientRects().length);
    if (e.target === (e.shiftKey ? stops[0] : stops.at(-1))) {
      e.preventDefault();
      (e.shiftKey ? stops.at(-1) : stops[0]).focus();
    }
  });
  function setPanelOpen(open) {
    if (open === document.body.classList.contains('panel-open')) return;
    if (open && keyStrip.classList.contains('open')) setKeyStripOpen(false);
    document.body.classList.toggle('panel-open', open);
    panelButton.classList.toggle('active', open);
    panelButton.setAttribute('aria-expanded', String(open));
    panel.inert = !open;
    isolatePanel(open && document.body.classList.contains('mobile'));
    if (open) {
      setQuickPickerOpen(false);
      panel.querySelector('.tab-btn.active').focus({preventScroll:true});
      thumbEpoch = Date.now();
      setTimeout(renderDisplayPane, 40);
    } else if (!document.querySelector('.modal-mask.open, dialog[open]')) {
      const invoker = getComputedStyle(panelButton).visibility === 'hidden' ? document.getElementById('zen-pill') : panelButton;
      invoker.focus({preventScroll:true});
    }
  }
  document.getElementById('btn-panel').onclick = () => setPanelOpen(!document.body.classList.contains('panel-open'));
  document.getElementById('btn-close-panel').onclick = () => setPanelOpen(false);
  document.getElementById('backdrop').onclick = () => setPanelOpen(false);

  let fsBarTimer = null;
  function syncFullscreenState() {
    const isFs = !!(document.fullscreenElement || document.webkitFullscreenElement);
    if (isFs) showRail(false, false);
    document.body.classList.toggle('is-fullscreen', isFs);
    if (!isFs) document.body.classList.remove('fs-bar-open');
    setTimeout(syncViewport, 60);
  }
  document.addEventListener('fullscreenchange', syncFullscreenState);
  document.addEventListener('webkitfullscreenchange', syncFullscreenState);

  document.getElementById('btn-zen').onclick = () => {
    showRail(false, false);
    document.body.classList.remove('fs-bar-open');
    document.body.classList.add('zen');
    document.getElementById('zen-pill').focus({preventScroll:true});
  };
  document.getElementById('zen-pill').onclick = () => {
    document.body.classList.remove('zen');
    if (document.body.matches('.is-fullscreen.mobile')) {
      document.body.classList.add('fs-bar-open');
      if (fsBarTimer) clearTimeout(fsBarTimer);
      fsBarTimer = setTimeout(() => {
        const inBar = document.activeElement.closest('#topbar');
        document.body.classList.remove('fs-bar-open');
        if (inBar && document.body.matches('.is-fullscreen.mobile')) document.getElementById('zen-pill').focus();
      }, 4500);
    }
    document.getElementById('btn-zen').focus({preventScroll:true});
  };
  document.getElementById('btn-fs').onclick = () => {
    const isFs = !!(document.fullscreenElement || document.webkitFullscreenElement);
    if (!isFs) {
      const el = document.documentElement;
      if (el.requestFullscreen) el.requestFullscreen();
      else if (el.webkitRequestFullscreen) el.webkitRequestFullscreen();
    } else {
      if (document.exitFullscreen) document.exitFullscreen();
      else if (document.webkitExitFullscreen) document.webkitExitFullscreen();
    }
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
      region.invalidate('显示器变化');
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

  // Microphone bridge: the plugin toggle only grants availability. Capture requires a trusted click.
  const mic = (() => {
    const id = 'audio.remote_microphone';
    const allow = document.getElementById('mic-allow');
    const start = document.getElementById('mic-start');
    const status = document.getElementById('mic-status');
    const banner = document.getElementById('mic-banner');
    const indicator = document.getElementById('mic-indicator');
    let session = null;

    function phase(text, capturing) {
      status.textContent = text;
      indicator.textContent = '● ' + text;
      banner.dataset.capturing = String(capturing);
      banner.hidden = false;
    }

    function stop(reason = '') {
      const s = session;
      if (!s) return;
      session = null; // Fence permission promises, old worklet messages and late socket callbacks first.
      clearTimeout(s.timer);
      s.stream?.getTracks().forEach(track => track.stop());
      if (s.permission) s.permission.onchange = null;
      s.socket?.close();
      if (s.requested && s.desktop.readyState === 1) s.desktop.send('mic:stop');
      if (s.node) {
        s.node.port.onmessage = null;
        s.node.port.close();
        s.node.disconnect();
      }
      s.source?.disconnect();
      s.context?.close().catch(() => {});
      banner.hidden = true;
      indicator.textContent = '';
      status.textContent = reason ? `已停止 · ${reason}` : '已关闭';
      start.disabled = !allow.checked || allow.disabled;
      if (reason) showToast(status.textContent);
    }

    function policy(plugins) {
      const p = plugins?.find(item => item.id === id);
      allow.disabled = !p;
      allow.checked = !!p?.enabled;
      if (!allow.checked) stop();
      start.disabled = !allow.checked || !!session;
      if (!session) status.textContent = !p ? '已关闭 · 主机未配置安全来源' :
        (allow.checked ? '已关闭 · 等待手动开始' : '已关闭 · 先允许映射，再点击开始');
    }
    allow.onchange = async () => {
      const enabled = allow.checked;
      if (!enabled) stop();
      allow.disabled = start.disabled = true;
      try {
        const r = await fetch(`/api/plugins/${id}/toggle`, {
          method: 'POST', headers: {'Content-Type':'application/json'}, body: JSON.stringify({enabled})
        });
        if (!r.ok || !(await r.json()).ok) throw new Error();
        policy([{id, enabled}]);
      } catch (_) {
        policy(null);
        status.textContent = '无法更新，请检查 HTTPS 来源和登录状态后刷新插件';
      }
    };

    // Executed only in an AudioWorklet. At most two pending messages if the UI thread stalls.
    function processorModule() {
      class MicFrames extends AudioWorkletProcessor {
        constructor() {
          super();
          this.frame = new DataView(new ArrayBuffer(960));
          this.pos = this.pending = 0;
          this.port.onmessage = () => { this.pending--; };
        }
        process(inputs) {
          const mono = inputs[0]?.[0];
          if (!mono) return true;
          for (const sample of mono) {
            const value = Math.max(-1, Math.min(1, sample));
            this.frame.setInt16(this.pos, Math.round(value * (value < 0 ? 32768 : 32767)), true);
            this.pos += 2;
            if (this.pos === 960) {
              if (this.pending < 2) {
                const buffer = this.frame.buffer;
                this.port.postMessage(buffer, [buffer]);
                this.pending++;
                this.frame = new DataView(new ArrayBuffer(960));
              }
              this.pos = 0;
            }
          }
          return true;
        }
      }
      registerProcessor('omnidesk-mic', MicFrames);
    }

    function deadline(s, ms) {
      clearTimeout(s.timer);
      s.timer = setTimeout(() => { if (session === s) stop('等待超时'); }, ms);
    }

    async function watchPermission(s) {
      // Some browsers only report revocation through the track's ended/mute events.
      if (!navigator.permissions?.query) return;
      try {
        const permission = await navigator.permissions.query({name:'microphone'});
        if (session !== s) return;
        s.permission = permission;
        permission.onchange = () => {
          if (session === s && permission.state !== 'granted') stop('麦克风许可已撤销');
        };
        if (permission.state === 'denied') stop('麦克风许可已撤销');
      } catch (_) { /* Permission descriptor unsupported. */ }
    }

    // Typing a word with Start still focused must not turn its next space into
    // a trusted click. Keep direct Space/Enter and pointer activation native.
    start.addEventListener('keydown', e => {
      if (e.isComposing || e.keyCode === 229 ||
          (e.key.length === 1 && e.key !== ' ' && !e.altKey && !e.ctrlKey && !e.metaKey)) start.blur();
    });
    start.onclick = async event => {
      if (!event.isTrusted || navigator.userActivation?.isActive === false || session || start.disabled) return;
      if (start.closest('[inert]')) return;
      if (!isAuthenticated || !ws || ws.readyState !== 1 || document.hidden) {
        status.textContent = '请先连接远程桌面'; return;
      }
      if (window.top !== window || !window.isSecureContext || location.protocol !== 'https:' ||
          !navigator.mediaDevices?.getUserMedia || !window.AudioWorkletNode) {
        status.textContent = '需要独立 HTTPS 页面和支持 AudioWorklet 的浏览器'; return;
      }
      const s = session = {desktop:ws, outstanding:0};
      start.disabled = true;
      phase('等待麦克风许可', false);
      deadline(s, 30000);
      let requesting = false;
      try {
        s.context = new AudioContext({sampleRate:24000, latencyHint:'interactive'});
        if (s.context.sampleRate !== 24000 || !s.context.audioWorklet) throw new Error();
        s.context.resume().catch(() => { if (session === s) stop('音频处理不可用'); });
        requesting = true;
        const stream = await navigator.mediaDevices.getUserMedia({audio:{channelCount:1},video:false});
        if (session !== s) { stream.getTracks().forEach(track => track.stop()); return; }
        requesting = false;
        s.stream = stream;
        phase('麦克风采集中 · 正在连接远端', true);
        deadline(s, 12000);
        const track = stream.getAudioTracks()[0];
        if (!track || track.readyState !== 'live') return stop('麦克风不可用');
        track.onended = track.onmute = () => { if (session === s) stop('设备或权限已中断'); };
        watchPermission(s);
        const url = URL.createObjectURL(new Blob([`(${processorModule.toString()})();`], {type:'text/javascript'}));
        try { await s.context.audioWorklet.addModule(url); } finally { URL.revokeObjectURL(url); }
        if (session !== s) return;
        if (ws !== s.desktop || ws.readyState !== 1 || document.hidden) return stop();
        s.requested = true;
        ws.send('mic:request');
      } catch (err) {
        if (session !== s) return;
        const reason = {NotAllowedError:'浏览器或策略未允许麦克风',NotFoundError:'没有麦克风',
          NotReadableError:'麦克风忙或不可用',SecurityError:'浏览器安全限制'};
        stop(requesting ? (reason[err.name] || '无法打开麦克风') : '无法初始化音频处理');
      }
    };

    function ticket(key) {
      const s = session;
      if (!s?.requested || s.socket || s.desktop !== ws) return;
      if (!key) return stop('远端未允许映射或已有共享');
      try { s.socket = new WebSocket(`wss://${location.host}/ws/microphone`); }
      catch (_) { return stop('无法建立安全连接'); }
      const audio = s.socket;
      audio.onopen = () => { if (session === s) audio.send(key); };
      audio.onerror = audio.onclose = () => { if (session === s) stop('音频通道已断开'); };
      audio.onmessage = ({data}) => {
        if (session !== s) return;
        if (data === 'backend-error') return stop('远端虚拟麦克风不可用');
        if ((data === 'ack' || data === 'drop') && s.outstanding > 0) {
          s.outstanding--;
          if (data === 'ack') {
            if (!s.live) phase(`正在共享麦克风 → ${location.host}`, true);
            s.live = true;
            deadline(s, 3500);
          }
          return;
        }
        if (data !== 'ready' || s.node) return stop('音频通道异常');
        try {
          s.source = s.context.createMediaStreamSource(s.stream);
          s.node = new AudioWorkletNode(s.context, 'omnidesk-mic', {
            numberOfOutputs:0, channelCount:1, channelCountMode:'explicit'
          });
          s.node.onprocessorerror = () => { if (session === s) stop('音频处理已中断'); };
          s.node.port.onmessage = ({data:pcm}) => {
            if (session !== s) return;
            s.node.port.postMessage(1);
            if (ws !== s.desktop || ws.readyState !== 1 || audio.readyState !== 1 || document.hidden) return stop();
            if (audio.bufferedAmount >= 4800 || s.outstanding >= 10) return;
            audio.send(pcm);
            s.outstanding++;
          };
          deadline(s, 3500);
          s.source.connect(s.node);
        } catch (_) { stop('无法连接音频处理器'); }
      };
    }

    document.getElementById('mic-stop').onclick = () => stop();
    window.addEventListener('pagehide', () => stop());
    document.addEventListener('visibilitychange', () => { if (document.hidden) stop(); });
    return {id, policy, stop, ticket};
  })();

  const PLUGIN_LABELS = {
    'display.eco_idle_vrr': '智能静默降频',
    'transfer.file_drop_portal': '拖拽传文件',
    'power.anti_sleep_keepalive': '防休眠保活',
    'input.system_chord_guard': '系统组合键直发',
    'capture.lossless_snapshot': '原画无损截屏',
    'privacy.physical_curtain': '物理防窥暗屏',
    'window.remote_screen_cage': '弹窗锁定当前屏',
    'clipboard.auto_sync': '共享剪贴板',
    'input.macos_ime_switcher': '跨端中英切换',
    'input.clipboard_bridge': '双向剪贴板',
    'wasm.cursor_foveated_roi': '光标焦点无损',
    'wasm.user.center_code_roi': '中心代码增强',
    'wasm.user.edge_spotlight': '底栏无损增强',
    'wasm.user.opt_top_corner_redact': '右上区域打码',
    'wasm.privacy_shield': '固定区域打码',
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
        showToast(`已存至远端: ${res.file.name} (${res.copied_path ? '路径已复制' : '未确认路径复制'})`);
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
    showToast('已请求原画 PNG，按当前设置打码', 'snapshot');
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

  // The generic enabled flag is a policy, never a brightness acknowledgement.
  const curtain = (() => {
    const id = 'privacy.physical_curtain';
    let pending = false, reading = false, dim = false, recover = false, epoch = 0;
    let label = '暗屏';
    let dockButton;
    // A saved restore target is normal while dimmed. It is not a failed restoration.
    const mixed = () => pending || (!dim && recover);
    const description = () => dim ? '已调暗，按下恢复原始亮度' :
      pending ? '正在核验亮度' : recover ? '恢复未确认，按下重试恢复' :
      label === '暗屏' ? '按下调暗物理显示器' : '亮度未核实，按下重试调暗';
    function describeButton(btn) {
      dockButton = btn;
      btn.setAttribute('aria-label', '物理防窥');
      btn.setAttribute('aria-description', description());
      btn.setAttribute('aria-pressed', mixed() ? 'mixed' : String(dim));
      btn.setAttribute('aria-disabled', String(pending));
      btn.setAttribute('aria-busy', String(pending));
    }
    function paint(next) {
      label = next;
      const box = document.getElementById('curtain-switch');
      if (box) {
        box.checked = dim;
        box.indeterminate = mixed();
        // Native disabling blurs a focused checkbox. Keep that one focusable but locked.
        box.disabled = pending && document.activeElement !== box;
        box.ariaDisabled = String(pending);
        box.ariaBusy = String(pending);
        box.ariaDescription = description();
        box.closest('.row').querySelector('span').textContent = `物理防窥 · ${label}`;
      }
      // Keep the same accessibility node through pending, completion and status polls.
      if (dockButton?.isConnected) {
        dockButton.classList.toggle('active', dim);
        dockButton.querySelector('.qbtn-lbl').textContent = label;
        describeButton(dockButton);
        return;
      }
      renderQuickDock();
    }
    function disconnect() {
      ++epoch;
      // Socket loss invalidates the reply, not the independent HTTP mutation.
      // Keep its single-flight lock until completion or the request deadline.
      recover = recover || pending;
      reading = dim = false;
      paint('待核');
    }
    async function request(next) {
      const change = typeof next === 'boolean';
      if (pending || (!change && reading)) return;
      const token = ++epoch;
      reading = !change;
      if (change) { pending = true; dim = false; paint('核验中'); }
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 6500);
      try {
        const response = await fetch(change ? `/api/plugins/${id}/toggle` : '/api/plugins/curtain/status', {
          signal: controller.signal, cache: 'no-store',
          ...(change ? {method: 'POST', headers: {'Content-Type':'application/json'}, body: JSON.stringify({enabled:next})} : {})
        });
        if (!response.ok) throw new Error();
        const r = await response.json();
        if (token !== epoch) return;
        if (r.id !== id || typeof r.restore_needed !== 'boolean') throw new Error();
        const valid = r.ok === true && r.error === null;
        dim = valid && r.enabled === true && r.brightness === 0 && r.restore_needed &&
          (r.restored === false || r.restored === undefined);
        const restored = valid && r.enabled === false && !r.restore_needed &&
          (r.restored === true && (r.brightness === null || r.brightness === 1) ||
           r.restored === undefined && r.brightness === 1);
        const idle = valid && !r.restore_needed && (r.brightness === 1 || r.brightness === null);
        // An unconfirmed off response must never redirect a restore retry to enable.
        recover = r.restore_needed || (next === false && !restored) || (!change && recover && !idle);
        if (change ? (next ? !dim : !restored) : !dim && !idle) {
          dim = false;
          const why = {unsupported:'平台不支持', no_outputs:'无可用物理输出', no_viewer:'无观看连接',
            snapshot_uncertain:'无法确认原始亮度，未调暗', topology_changed:'输出已变化',
            restore_uncertain:'无法确认全部输出，恢复未完成', restore_incomplete:'未能核实所有输出已恢复',
            restore_failed:'恢复命令失败', restore_pending:'请先恢复原始亮度',
            unavailable:'无法运行 xrandr', timeout:'命令超时', command_failed:'命令失败'}[r.error] || '亮度未核实';
          if (change) showToast(`${why}，请检查物理屏幕${recover ? '，再次点击尝试恢复' : ''}`);
          label = recover ? '重试恢复' : '未核实';
        } else {
          label = dim ? '已调暗' : recover ? '重试恢复' : '暗屏';
          if (change) showToast(dim ? 'X11 已回读亮度 0' :
            r.brightness === 1 ? 'X11 已回读亮度 1' : 'X11 已核实各输出恢复原始亮度');
        }
      } catch (_) {
        if (token !== epoch) return;
        recover = recover || dim || change;
        dim = false;
        label = recover ? '重试恢复' : '未核实';
        if (change) showToast('未能核实亮度，请检查物理屏幕');
      } finally {
        clearTimeout(timer);
        if (token === epoch) { pending = reading = false; paint(label); }
        else if (change) {
          pending = false;
          paint('待核');
          checkVisible();
        }
      }
    }
    const refresh = () => request();
    function checkVisible() {
      if (ws?.readyState === 1 && !document.hidden) refresh();
    }
    document.addEventListener('visibilitychange', () => {
      if (document.hidden && dim) disconnect();
      else checkVisible();
    });
    setInterval(() => { if (dim || recover) checkVisible(); }, 5000);
    return {id, disconnect, refresh, describeButton, toggle: () => request(!dim && !recover),
      active: () => dim, label: () => label, bind(box) {
        box.id = 'curtain-switch';
        box.ariaLabel = '物理防窥';
        box.onclick = e => { if (pending) e.preventDefault(); };
        paint(label);
      }};
  })();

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
  document.getElementById('btn-region').onclick = region.open;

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
      id: 'clip_sync',
      name: '共享剪贴板',
      pluginId: 'clipboard.auto_sync',
      label: () => clipSync.enabled() ? '共剪' : '停剪',
      active: clipSync.enabled,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><rect x="8" y="2" width="8" height="4" rx="1"/><path d="m9 14 2 2 4-4"/></svg>',
      run: clipSync.toggle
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
      name: '物理防窥 · X11 亮度回读',
      pluginId: 'privacy.physical_curtain',
      label: curtain.label,
      active: curtain.active,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8"/><path d="M12 17v4"/><path d="m4 5 16 10"/></svg>',
      run: curtain.toggle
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
      run: clipSync.open
    },
    {
      id: 'snapshot',
      name: '区域截图与录制 / 原画全屏',
      pluginId: 'capture.lossless_snapshot',
      label: () => '截屏',
      active: () => false,
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z"/><circle cx="12" cy="13" r="3"/></svg>',
      run: region.open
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
      label: () => (touchMode === 'joystick' ? '摇杆' : (touchMode === 'trackpad' ? '触板' : '直触')),
      active: () => touchMode !== 'direct',
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 3l15 7.5-6.5 2L10 19z"/></svg>',
      run: toggleTouchTrackpadMode
    },
    {
      id: 'top_redact',
      name: '右上区域打码',
      pluginId: 'wasm.user.opt_top_corner_redact',
      label: () => '打码',
      active: () => !!pluginEnabledMap['wasm.user.opt_top_corner_redact'],
      icon: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M9.88 9.88a3 3 0 1 0 4.24 4.24"/><path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68"/><path d="M6.61 6.61A13.526 13.526 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61"/><line x1="2" y1="2" x2="22" y2="22"/></svg>',
      run: () => togglePluginById('wasm.user.opt_top_corner_redact', '已请求开启右上区域打码，请逐屏核对', '已请求关闭右上区域打码')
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
    items: ['win_mgr', 'win_cage', 'clip_sync', 'ime', 'curtain', 'show_desktop', 'clipboard', 'snapshot'],
    pinned_apps: [],
    collapsed: false,
    y_ratio: 0.5
  };

  try {
    const cached = JSON.parse(localStorage.getItem('omnidesk_quick_dock') || 'null');
    if (cached && Array.isArray(cached.items)) {
      quickDockPrefs = { pinned_apps: [], ...cached };
      if (!Array.isArray(quickDockPrefs.pinned_apps)) quickDockPrefs.pinned_apps = [];
    }
  } catch (_) {}

  const quickDockEl = document.getElementById('quick-dock');
  const qdItemsEl = document.getElementById('qd-items');
  const qdPickerEl = document.getElementById('qd-picker');
  const qdGridEl = document.getElementById('qd-grid');
  const qdEditBtn = document.getElementById('qd-edit');
  const qdFoldBtn = document.getElementById('qd-fold');

  function applyQuickDockPosition() {
    const ratio = Math.max(0.15, Math.min(0.85, quickDockPrefs.y_ratio || 0.5));
    const y = `${ratio * 100}dvh`;
    quickDockEl.style.setProperty('--qd-y', y);
    qdPickerEl.style.setProperty('--qd-y', y);
    const collapsed = !!quickDockPrefs.collapsed;
    quickDockEl.classList.toggle('collapsed', collapsed);
    qdFoldBtn.setAttribute('aria-expanded', String(!collapsed));
    qdFoldBtn.title = collapsed ? '展开快捷悬浮栏' : '收起快捷悬浮栏';
    qdFoldBtn.querySelector('span').textContent = collapsed ? '展开' : '收起';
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
    updateQuickPickerPins();
    if (document.body.classList.contains('panel-open')) refreshPlugins();
    persistQuickDockPrefs();
  }

  const APP_COLORS = ['#3b82f6', '#10b981', '#8b5cf6', '#f59e0b', '#ec4899', '#06b6d4', '#ef4444'];
  function appBadgeColor(key) {
    let h = 0;
    const s = String(key || 'a');
    for (let i = 0; i < s.length; i++) h = ((h << 5) - h + s.charCodeAt(i)) | 0;
    return APP_COLORS[Math.abs(h) % APP_COLORS.length];
  }

  function shortAppLabel(appClass, title, full = false) {
    const c = (appClass || '').toLowerCase();
    if (c.includes('wechat') || c.includes('weixin')) return '微信';
    if (c.includes('microsoft-edge')) return 'Edge';
    if (c.includes('google-chrome') || c.includes('chromium')) return 'Chrome';
    if (c.includes('opencode')) return 'OpenCode';
    if (c.includes('antigravity')) return 'AGY';
    if (c.includes('chatgpt')) return 'GPT';
    if (c === 'code' || c.includes('vscode')) return 'Code';
    if (c.includes('clash')) return 'Clash';
    if (c.includes('nautilus') || c.includes('files')) return '文件';
    if (c.includes('terminal') || c.includes('alacritty') || c.includes('kitty')) return '终端';
    if (c.includes('vlc')) return 'VLC';
    if (c.includes('deskflow')) return 'Deskflow';
    if (c.includes('cursor')) return 'Cursor';
    if (c.includes('blender')) return 'Blender';
    const raw = (appClass || title || 'App').replace(/^org\.gnome\./i, '');
    return (full ? raw : raw.split(/[.\s_-]+/)[0].slice(0, 5)) || 'App';
  }

  function togglePinnedApp(appClass, label, titleHint = '') {
    if (!appClass) return;
    if (!Array.isArray(quickDockPrefs.pinned_apps)) quickDockPrefs.pinned_apps = [];
    const key = appClass.toLowerCase();
    const idx = quickDockPrefs.pinned_apps.findIndex((a) => (a.app_class || '').toLowerCase() === key);
    if (idx >= 0) {
      quickDockPrefs.pinned_apps.splice(idx, 1);
      showToast(`已取消固定：${label}`);
    } else {
      quickDockPrefs.pinned_apps.push({
        id: key,
        label: label || shortAppLabel(appClass, ''),
        app_class: appClass,
        title_hint: titleHint || ''
      });
      showToast(`已固定到右侧：${label}（点击自动切屏）`);
    }
    renderQuickDock();
    drawApps();
    updateQuickPickerPins();
    persistQuickDockPrefs();
  }

  async function switchToPinnedApp(app) {
    try {
      const r = await fetch('/api/windows/switch-app', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          app_class: app.app_class,
          title_hint: app.title_hint || ''
        })
      }).then(x => x.json());
      if (r && r.ok) {
        if (typeof r.monitor_id === 'number' && r.monitor_id !== currentMon) {
          connectStream(r.monitor_id);
        }
        showToast(`已切至 ${app.label}（${r.monitor_name || '#' + r.monitor_id}）`);
        canvas.focus();
      } else {
        showToast((r && r.error) || `未找到 ${app.label}`);
      }
    } catch (_) {
      showToast('切换应用失败');
    }
  }

  function renderQuickDock() {
    const scroll = qdItemsEl.scrollTop;
    const focused = document.activeElement;
    const restoreItem = focused?.parentElement === qdItemsEl && focused.dataset.item;
    applyQuickDockPosition();
    qdItemsEl.innerHTML = '';
    for (const id of quickDockPrefs.items) {
      const spec = QUICK_CATALOG.find(x => x.id === id);
      if (!spec) continue;
      const btn = document.createElement('button');
      btn.className = 'qbtn' + (spec.active() ? ' active' : '');
      btn.dataset.item = id;
      btn.title = id === 'alt_tab' ? `${spec.name} (Alt+Tab)` : spec.name;
      btn.setAttribute('aria-label', btn.title);
      if (id === 'curtain') curtain.describeButton(btn);
      btn.innerHTML = `${spec.icon}<span class="qbtn-lbl">${spec.label()}</span>`;
      btn.onclick = () => spec.run();
      qdItemsEl.appendChild(btn);
      if (restoreItem === id) btn.focus({preventScroll:true});
    }
    const apps = quickDockPrefs.pinned_apps || [];
    if (apps.length) {
      const sep = document.createElement('div');
      sep.className = 'qd-sep';
      qdItemsEl.appendChild(sep);
      for (const app of apps) {
        const btn = document.createElement('button');
        btn.className = 'qbtn app-pin';
        btn.title = `${app.label}（点击自动切屏并置顶 · 右键取消固定）`;
        btn.setAttribute('aria-label', btn.title);
        const ch = (app.label || app.app_class || '?').trim()[0] || '?';
        const bg = appBadgeColor(app.app_class || app.label);
        btn.innerHTML = `<span class="app-badge" style="background:${bg};">${escapeHtml(ch)}</span><span class="qbtn-lbl">${escapeHtml((app.label || '').slice(0, 4))}</span>`;
        btn.onclick = () => switchToPinnedApp(app);
        btn.oncontextmenu = (ev) => {
          ev.preventDefault();
          togglePinnedApp(app.app_class, app.label);
        };
        qdItemsEl.appendChild(btn);
      }
    }
    qdItemsEl.scrollTop = scroll;
  }

  // Reflect pin changes without rebuilding the menu or reloading the app list.
  function updateQuickPickerPins() {
    if (!qdPickerEl.classList.contains('open')) return;
    for (const btn of qdPickerEl.querySelectorAll('button')) {
      const pinned = btn.dataset.item
        ? quickDockPrefs.items.includes(btn.dataset.item)
        : quickDockPrefs.pinned_apps.some(a => (a.app_class || '').toLowerCase() === btn.dataset.app);
      btn.classList.toggle('pinned', pinned);
      btn.setAttribute('aria-pressed', String(pinned));
      btn.lastElementChild.textContent = pinned ? '✓' : '+';
    }
  }

  async function renderQuickPickerApps() {
    const box = document.getElementById('qd-apps-list');
    if (!box) return;
    box.innerHTML = '<div class="sub" style="padding:4px 2px;">加载运行中的应用...</div>';
    try {
      const r = await fetch('/api/windows').then(x => x.json());
      const mons = Object.fromEntries((r.monitors || []).map(m => [m.id, m.name]));
      const seen = new Map();
      for (const w of (r.windows || [])) {
        const k = (w.app_class || '').toLowerCase();
        if (!k || seen.has(k)) continue;
        seen.set(k, {
          app_class: w.app_class,
          label: shortAppLabel(w.app_class, w.title),
          mon: mons[w.monitor_id] || `#${w.monitor_id}`
        });
      }
      box.innerHTML = '';
      if (!seen.size) {
        box.innerHTML = '<div class="sub" style="padding:4px 2px;">暂无运行中应用</div>';
        return;
      }
      for (const [k, item] of seen.entries()) {
        const b = document.createElement('button');
        b.className = 'qd-app-opt';
        b.dataset.app = k;
        b.innerHTML = `<span>${escapeHtml(item.label)}</span><span class="sub-mon">${escapeHtml(item.mon)}</span><span aria-hidden="true"></span>`;
        b.onclick = (e) => {
          e.stopPropagation();
          togglePinnedApp(item.app_class, item.label);
        };
        box.appendChild(b);
      }
      updateQuickPickerPins();
    } catch (_) {
      box.innerHTML = '<div class="sub" style="padding:4px 2px;">读取失败</div>';
    }
  }

  function renderQuickPicker() {
    qdGridEl.innerHTML = '';
    for (const spec of QUICK_CATALOG) {
      const b = document.createElement('button');
      b.className = 'qd-opt';
      b.dataset.item = spec.id;
      b.innerHTML = `<span>${spec.name}</span><span aria-hidden="true"></span>`;
      b.onclick = (e) => {
        e.stopPropagation();
        toggleQuickItemPinned(spec.id);
      };
      qdGridEl.appendChild(b);
    }
    updateQuickPickerPins();
    renderQuickPickerApps();
  }

  function setQuickPickerOpen(open) {
    qdPickerEl.classList.toggle('open', open);
    qdEditBtn.classList.toggle('active', open);
    qdEditBtn.setAttribute('aria-expanded', String(open));
    if (open) renderQuickPicker();
  }

  qdEditBtn.onclick = () => setQuickPickerOpen(!qdPickerEl.classList.contains('open'));

  qdFoldBtn.onclick = (e) => {
    e.stopPropagation();
    quickDockPrefs.collapsed = !quickDockPrefs.collapsed;
    if (quickDockPrefs.collapsed) setQuickPickerOpen(false);
    applyQuickDockPosition();
    persistQuickDockPrefs();
  };

  window.addEventListener('pointerdown', (e) => {
    if (qdPickerEl.classList.contains('open') && !qdPickerEl.contains(e.target) && !qdEditBtn.contains(e.target)) {
      setQuickPickerOpen(false);
    }
  });

  // Vertical Y-drag along right edge via `#qd-grip`
  const qdGrip = document.getElementById('qd-grip');
  let gripDragId = null;
  let gripOffset = 0;
  qdGrip.addEventListener('pointerdown', (e) => {
    gripDragId = e.pointerId;
    const rect = quickDockEl.getBoundingClientRect();
    gripOffset = rect.top + rect.height / 2 - e.clientY;
    qdGrip.setPointerCapture(e.pointerId);
    e.preventDefault();
  });
  qdGrip.addEventListener('pointermove', (e) => {
    if (e.pointerId !== gripDragId) return;
    quickDockPrefs.y_ratio = Math.max(0.15, Math.min(0.85, (e.clientY + gripOffset) / Math.max(1, window.innerHeight)));
    applyQuickDockPosition();
  });
  qdGrip.addEventListener('pointerup', (e) => {
    if (e.pointerId !== gripDragId) return;
    gripDragId = null;
    try { qdGrip.releasePointerCapture(e.pointerId); } catch (_) {}
    persistQuickDockPrefs();
  });

  // Running apps are independent of the optional pinned shortcuts in the tools pod.
  const rail = document.getElementById('app-rail');
  const railApps = document.getElementById('rail-apps');
  const railInfo = document.getElementById('rail-info');
  const railOpen = document.getElementById('rail-open');
  const railSingle = document.getElementById('rail-single');
  const railMulti = document.getElementById('rail-multi');
  const railRestore = document.getElementById('rail-restore');
  const railForget = document.getElementById('rail-forget');
  const layoutDialog = document.getElementById('layout-dialog');
  const compactRail = matchMedia('(max-width: 900px), (max-height: 500px)');
  viewId = (() => {
    const fresh = Array.from(crypto.getRandomValues(new Uint32Array(4))).join('-');
    try {
      const key = 'omnidesk_view';
      // New tabs may inherit an opener's sessionStorage. Only a reload of
      // this document should reclaim an existing single-screen session.
      const old = sessionStorage.getItem(key);
      if (old && performance.getEntriesByType('navigation')[0]?.type === 'reload') return old;
      sessionStorage.setItem(key, fresh);
      return fresh;
    } catch (_) { return fresh; }
  })();
  let railData = { windows: [], monitors: [] };
  let railDrag = null, expandedApp = null, appSignature = '', railBusy = false;
  let railRevision = 0, railReading = false, proposedLayout = null;
  const readRailWindows = () => fetch('/api/windows', {
    headers: {'X-OmniDesk-View': viewId}, cache: 'no-store'
  }).then(r => r.json());

  function showRail(open, focus = true) {
    rail.hidden = !open;
    railOpen.hidden = open;
    document.body.classList.toggle('rail-shown', open);
    if (open) {
      if (focus) {
        releaseAllInputs();
        (railApps.querySelector('[aria-current=true]') || railApps.firstElementChild || document.getElementById('rail-overview')).focus();
        refreshRail();
      }
    } else if (focus) canvas.focus();
  }
  railOpen.onclick = () => showRail(true);
  entry.addEventListener('focus', () => {
    if (compactRail.matches && !rail.hidden) showRail(false, false);
  });
  document.getElementById('rail-fold').onclick = () => showRail(false);
  document.getElementById('rail-refresh').onclick = () => refreshRail();
  document.getElementById('rail-overview').onclick = openWindowManager;
  document.getElementById('rail-tools').onclick = () => {
    if (compactRail.matches) showRail(false, false);
    if (quickDockPrefs.collapsed) qdFoldBtn.click();
    setQuickPickerOpen(true);
    qdPickerEl.querySelector('button')?.focus();
  };
  compactRail.addEventListener('change', () => {
    if (isAuthenticated && compactRail.matches) showRail(false, false);
  });
  railApps.addEventListener('keydown', e => {
    if (!['ArrowUp','ArrowDown','Home','End'].includes(e.key)) return;
    const items = [...railApps.querySelectorAll('button')];
    const offset = e.key === 'ArrowDown' ? 1 : -1;
    e.preventDefault();
    items[e.key === 'Home' ? 0 : e.key === 'End' ? items.length - 1 :
      (items.indexOf(e.target) + offset + items.length) % items.length]?.focus();
  });

  function railMessage(text, warn = false) {
    if (railInfo.textContent !== text) railInfo.textContent = text;
    railInfo.classList.toggle('warn', warn);
  }

  function canGather(m) {
    return m && !m.is_virtual && m.name !== 'X11-ROOT-0' && m.width > 16 && m.height > 16;
  }

  function updateRailMode() {
    const {mode, owner, failed, target, recovery_lost: lost} = railLayout;
    const multi = mode === 'multi', pending = mode === 'pending';
    const mon = railData.monitors.find(m => m.id === currentMon);
    railSingle.setAttribute('aria-pressed', String(mode === 'single'));
    railMulti.setAttribute('aria-pressed', String(multi));
    railSingle.disabled = railBusy || !multi || !railData.layout_supported || !canGather(mon);
    railMulti.disabled = railBusy || multi || !owner || !!lost;
    railRestore.hidden = multi || !!lost;
    const note = document.getElementById('rail-recovery-note');
    note.hidden = multi;
    note.textContent = lost ? '请手动检查窗口位置。重新连接不会恢复原记录。' : railLayout.guarded
      ? '停止前请先恢复。保护进程或 X11 连接丢失后无法恢复。'
      : '请在停止或重启服务前恢复布局。服务退出后记录会丢失。';
    railRestore.disabled = railBusy || !owner || !!lost;
    railRestore.textContent = pending ? '重试恢复原布局' : '恢复原布局';
    railForget.hidden = !pending || !owner;
    railForget.disabled = railBusy;
    railOpen.textContent = lost ? '无法恢复' : multi ? '应用' : pending ? '待恢复' : '单屏 · 应用';
    railApps.inert = railBusy;
    if (railBusy) railMessage('正在处理，请稍候…');
    else if (lost) railMessage('恢复进程或 X11 连接已中断，无法安全恢复。', true);
    else if (!multi && !owner) railMessage('其他视图正在管理布局', true);
    else if (pending) railMessage(`${failed} 个窗口待恢复。请接回 ${railLayout.remaining_screens?.join('、') || '原屏幕'} 或检查窗口后重试。`, true);
    else if (!multi) railMessage(`${target} · ${failed ? `${failed} 个窗口未收拢` : '新窗口自动收拢'}`, !!failed);
    else if (!railData.layout_supported) railMessage(railData.monitors.length ? '单屏收拢需要 Linux X11' : '正在读取窗口…');
    else if (!canGather(mon)) railMessage('请切到物理屏幕再收拢');
    else railMessage('点击切屏 · 拖至顶部屏幕');
  }

  function acceptRailData(data) {
    railData = data;
    railLayout = data.layout || {mode:'multi'};
    if (railLayout.mode === 'single' && railLayout.owner && currentMon !== railLayout.monitor_id) {
      if (ws) connectStream(railLayout.monitor_id);
      else currentMon = railLayout.monitor_id;
    }
    updateRailMode();
    drawApps();
  }

  async function refreshRail() {
    if (railReading || railBusy || railDrag || layoutDialog.open || region.blocked()) return;
    railReading = true;
    const revision = ++railRevision;
    try {
      const data = await readRailWindows();
      if (revision !== railRevision || railDrag || winModal.classList.contains('open') || layoutDialog.open || region.blocked()) return;
      if (!data.ok && data.layout?.recovery_lost) {
        acceptRailData(data);
        return;
      }
      if (!data.ok) throw Error(data.error);
      acceptRailData(data);
      if (isAuthenticated && data.monitors.length) {
        const old = monitors.map(x => x.monitor);
        if (JSON.stringify(old) !== JSON.stringify(data.monitors)) {
          monitors = data.monitors.map(monitor => ({monitor}));
          renderHudMonitors();
          if (document.body.classList.contains('panel-open')) renderDisplayPane();
        }
        if (ws && !(railLayout.mode === 'single' && railLayout.owner) && !monitors.some(x => x.monitor.id === currentMon)) {
          connectStream(monitors[0].monitor.id);
        }
      }
    } catch (_) {
      if (revision === railRevision) {
        railSingle.disabled = true;
        if (!railLayout.recovery_lost) railMessage('窗口读取失败 · 请刷新', true);
      }
    } finally { railReading = false; }
  }
  setInterval(() => {
    if (isAuthenticated && !document.hidden && !winModal.classList.contains('open')) refreshRail();
  }, 2500);

  function requestLayout(action) {
    if (railBusy || layoutDialog.open) return;
    const mon = railData.monitors.find(m => m.id === currentMon);
    const gathering = action === 'gather';
    if (gathering && !canGather(mon)) return;
    proposedLayout = gathering ? {action, monitor_id: mon.id, name: mon.name} : {action};
    const sources = new Set(railData.monitors.filter(canGather).map(m => m.id));
    const count = railData.windows.filter(w => sources.has(w.monitor_id) && w.monitor_id !== currentMon).length;
    document.getElementById('layout-title').textContent = gathering ? `收拢到 ${mon.name}？` : '放弃未恢复的布局？';
    document.getElementById('layout-detail').textContent = gathering
      ? `将移动其他物理屏幕上的 ${count} 个窗口，并收拢新窗口。这会影响远端所有使用者。检测到断开 15 秒后将自动尝试恢复。`
      : '保留当前窗口位置并删除剩余恢复记录。此操作不可撤销。';
    const warning = document.getElementById('layout-warning');
    warning.hidden = !gathering;
    if (gathering) warning.textContent = '原布局仅保存在内存中。请在停止或重启服务前先恢复布局。服务正常退出时会尝试恢复，但不保证成功；' + (railLayout.guarded
      ? '仅主进程退出时，保护进程会尝试恢复未改动的收拢窗口。保护进程被强制结束会丢失恢复记录。X11 连接中断后无法恢复。'
      : '崩溃或强制结束会丢失恢复记录。');
    layoutDialog.setAttribute('aria-describedby', gathering ? 'layout-detail layout-warning' : 'layout-detail');
    document.getElementById('layout-confirm').textContent = gathering ? '确认收拢' : '放弃记录';
    layoutDialog.returnValue = '';
    releaseAllInputs();
    layoutDialog.showModal();
  }
  layoutDialog.onclose = () => {
    if (layoutDialog.returnValue === 'ok') changeLayout(proposedLayout);
    proposedLayout = null;
  };
  railSingle.onclick = () => requestLayout('gather');
  railForget.onclick = () => requestLayout('forget');
  railRestore.onclick = railMulti.onclick = () => changeLayout({action:'restore'});

  async function changeLayout(body) {
    if (railBusy) return;
    if (body.action === 'gather' && body.monitor_id !== currentMon) return showToast('屏幕已变更，请重新确认');
    railBusy = true;
    ++railRevision;
    updateRailMode();
    try {
      const result = await fetch('/api/windows/layout', {
        method:'POST', headers:{'Content-Type':'application/json', 'X-OmniDesk-View':viewId}, body:JSON.stringify(body)
      }).then(r => r.json());
      if (!result.ok) throw Error(result.error || '布局操作失败');
      railLayout = result.layout;
      showToast(railLayout.mode === 'pending' ? '部分窗口待恢复' : railLayout.mode === 'single'
        ? `已进入单屏 · ${railLayout.target}` : body.action === 'forget' ? '已放弃剩余记录' : '已恢复多屏布局');
    } catch (error) { showToast(error.message || '请刷新检查布局'); }
    finally {
      railBusy = false;
      updateRailMode();
      await refreshRail();
      if (document.activeElement === document.body) (railRestore.hidden ? railSingle : railRestore).focus();
    }
  }

  // One request per live app, including a cached miss for icon-less clients.
  const railIcons = new Map();
  function appIcon(key, label, w) {
    const badge = document.createElement('span');
    badge.className = 'rail-icon';
    badge.setAttribute('aria-hidden', 'true');
    badge.style.background = appBadgeColor(`app:${key}`);
    badge.textContent = [...label][0].toUpperCase();
    if (!railData.layout_supported) return badge;
    if (!railIcons.has(key)) {
      const pixels = fetch(`/api/windows/${w.id}/icon`).then(r => r.arrayBuffer())
        .then(buf => buf.byteLength === 4096 ? new ImageData(new Uint8ClampedArray(buf), 32, 32) : null)
        .catch(() => null);
      railIcons.set(key, {id:w.id, pixels});
    }
    railIcons.get(key).pixels.then(image => {
      if (!image || !badge.isConnected) return;
      const icon = document.createElement('canvas');
      icon.width = icon.height = 32;
      icon.className = badge.className;
      icon.setAttribute('aria-hidden', 'true');
      icon.getContext('2d').putImageData(image, 0, 0);
      badge.replaceWith(icon);
    });
    return badge;
  }

  function drawApps() {
    const groups = new Map();
    const names = new Map(railData.monitors.map(m => [m.id, m.name]));
    for (const w of railData.windows) {
      const key = w.app_class?.toLowerCase() || `#${w.id}`;
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key).push(w);
    }
    const pins = (quickDockPrefs.pinned_apps || []).map(p => (p.app_class || '').toLowerCase());
    const order = key => pins.includes(key) ? pins.indexOf(key) : Infinity;
    const keys = [...groups.keys()].sort((a,b) => order(a)-order(b) || a.localeCompare(b));
    const signature = JSON.stringify([railLayout.mode, expandedApp, pins, [...names],
      railData.windows.map(w => [w.id, w.pid, w.title, w.app_class, w.monitor_id, w.is_active, w.is_minimized])]);
    if (signature === appSignature) return;
    appSignature = signature;
    for (const [key, icon] of railIcons) {
      if (!groups.get(key)?.some(w => w.id === icon.id)) railIcons.delete(key);
    }
    const previous = document.activeElement?.dataset.railKey;
    const scroll = railApps.scrollTop;
    railApps.replaceChildren();
    function entry(key, list, child) {
      const w = list[0];
      const title = w.title || w.app_class || '未命名窗口';
      const label = child ? title : shortAppLabel(w.app_class, title, true);
      const displays = [...new Set(list.map(x => names.get(x.monitor_id) || `#${x.monitor_id}`))].join(' · ');
      const b = document.createElement('button');
      b.dataset.railKey = child ? `w${w.id}` : `a${key}`;
      b.title = `${list.length > 1 ? label : title} · ${displays}`;
      b.setAttribute('aria-current', String(list.some(x => x.is_active)));
      if (child) b.className = 'rail-window';
      else {
        b.dataset.group = key;
        b.append(appIcon(key, label, w));
      }
      const caption = document.createElement('span');
      caption.className = 'rail-caption';
      caption.textContent = `${!child && pins.includes(key) ? '★ ' : ''}${label}${list.length > 1 ? ` ×${list.length}` : ''}`;
      const detail = document.createElement('small');
      detail.textContent = `${displays}${list.length === 1 && w.is_minimized ? ' · 最小化' : ''}`;
      caption.append(detail);
      b.append(caption);
      if (list.length > 1) {
        b.setAttribute('aria-expanded', String(expandedApp === key));
        b.onclick = () => { expandedApp = expandedApp === key ? null : key; drawApps(); };
      } else {
        b.onclick = () => selectWindow(w);
        b.draggable = railLayout.mode === 'multi';
        b.ondragstart = e => {
          railDrag = w;
          e.dataTransfer.setData('application/x-omnidesk-window', String(w.id));
          e.dataTransfer.effectAllowed = 'move';
        };
        b.ondragend = clearRailDrag;
      }
      railApps.append(b);
    }
    for (const key of keys) {
      const list = groups.get(key);
      entry(key, list, false);
      if (key === expandedApp && list.length > 1) for (const w of list) entry(key, [w], true);
    }
    if (!keys.length) railApps.textContent = '暂无运行窗口';
    railApps.scrollTop = scroll;
    if (previous) ([...railApps.children].find(b => b.dataset.railKey === previous) || railApps.firstElementChild)?.focus({preventScroll:true});
  }

  function clearRailDrag() {
    railDrag = null;
    document.querySelectorAll('#hud-monitors .rail-target').forEach(el => el.classList.remove('rail-target'));
  }
  function bindRailTarget(btn, mon) {
    btn.ondragover = e => {
      if (!railDrag || railLayout.mode !== 'multi' || mon.is_virtual) return;
      e.preventDefault();
      btn.classList.add('rail-target');
    };
    btn.ondragleave = () => btn.classList.remove('rail-target');
    btn.ondrop = e => {
      if (!railDrag || railLayout.mode !== 'multi' || mon.is_virtual) return;
      e.preventDefault();
      const w = railDrag;
      clearRailDrag();
      if (w.monitor_id !== mon.id) selectWindow(w, mon);
    };
  }
  async function selectWindow(w, moveTo = null) {
    if (railBusy) return;
    const revision = ++railRevision;
    const body = {window_id:w.id, pid:w.pid, app_class:w.app_class || ''};
    if (moveTo) Object.assign(body, {monitor_id:moveTo.id, monitor_name:moveTo.name, activate:true});
    railBusy = true;
    updateRailMode();
    try {
      const r = await fetch(`/api/windows/${moveTo ? 'move' : 'switch-app'}`, {
        method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(body)
      }).then(x => x.json());
      if (revision !== railRevision) return;
      if (!r.ok) throw Error(r.error || '窗口已关闭');
      if (moveTo) {
        await new Promise(resolve => setTimeout(resolve, 160));
        const now = await readRailWindows();
        if (!now.windows?.some(x => x.id === w.id && x.monitor_id === moveTo.id)) throw Error('未确认移动，请刷新');
        acceptRailData(now);
        showToast(`已移至 ${moveTo.name}`);
      } else {
        if (!(railLayout.mode === 'single' && railLayout.owner) && Number.isInteger(r.monitor_id) && r.monitor_id !== currentMon) connectStream(r.monitor_id);
        if (compactRail.matches) showRail(false, false);
        canvas.focus();
      }
    } catch (error) { showToast(error.message || '操作失败'); }
    finally { railBusy = false; updateRailMode(); refreshRail(); }
  }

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
    const version = clipSync.version();
    try {
      const res = await fetch('/api/plugins').then(r => r.json());
      for (const p of res.plugins || []) clipSync.applyPlugin(p, version);
      mic.policy(res.plugins);
      renderQuickDock();
    } catch (_) {}
  }

  async function refreshPlugins() {
    const version = clipSync.version();
    refreshTransferredFiles();
    const res = await fetch('/api/plugins').then(r => r.json());
    const wrap = document.getElementById('plugin-list');
    wrap.innerHTML = '';
    mic.policy(res.plugins);
    for (const p of res.plugins || []) {
      if (p.id === mic.id) continue;
      clipSync.applyPlugin(p, version);
      const qid = PLUGIN_TO_QUICK_ID[p.id];
      const isPinned = qid ? quickDockPrefs.items.includes(qid) : false;
      const labelId = `plugin-label-${wrap.childElementCount}`;
      const row = document.createElement('div');
      row.className = 'row';
      row.innerHTML = `
        <span id="${labelId}" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;min-width:0;flex:1;" title="${p.description || p.id}">${shortPluginLabel(p)}</span>
        ${qid ? `<button class="pin-chip${isPinned ? ' pinned' : ''}" type="button" title="固定到右侧悬浮栏">${isPinned ? '已悬浮' : '+悬浮'}</button>` : ''}
        <label class="sw">
          <input type="checkbox" aria-labelledby="${labelId}" ${p.id !== curtain.id && p.enabled ? 'checked' : ''} />
          <span class="sw-track"></span>
        </label>
      `;
      if (qid) {
        row.querySelector('.pin-chip').onclick = () => toggleQuickItemPinned(qid);
      }
      row.querySelector('input').onchange = async (ev) => {
        if (p.id === curtain.id) return curtain.toggle();
        if (clipSync.isSetting(p.id)) {
          await clipSync.setPlugin(p.id, ev.target.checked);
          ev.target.checked = !!pluginEnabledMap[p.id];
          return;
        }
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
      if (p.id === curtain.id) {
        curtain.bind(row.querySelector('input'));
        curtain.refresh();
      }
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
    if (!isPreview) mic.stop();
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
        quickDockPrefs = { pinned_apps: [], ...qRes.prefs };
        if (!Array.isArray(quickDockPrefs.pinned_apps)) quickDockPrefs.pinned_apps = [];
      }
    } catch (_) {}
    await Promise.all([refreshTopology(), refreshImeStatus(), syncPluginStateMap()]);
    renderQuickDock();
    connectStream(currentMon);
    refreshRail();
    showRail(!compactRail.matches && !isPopout && !document.body.classList.contains('zen'), false);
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
"###
);
