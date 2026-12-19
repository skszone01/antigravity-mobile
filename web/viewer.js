// Zero-Refresh Custom Pinch-Zoom & Pan Lightbox for iOS Safari / PWA.
// Completely isolates touch gestures so zooming deeply never triggers Safari page zoom,
// pull-to-refresh, swipe-back reload, or WebKit OOM jetsam crashes.

import { formatBytes } from './markdown.js';

const MIN_SCALE = 1;
const MAX_SCALE = 8;

export function createImageViewer({ onToast }) {
  const root = document.getElementById('lightbox');
  const viewport = document.getElementById('lbViewport');
  const stage = document.getElementById('lbStage');
  const img = document.getElementById('lbImg');
  const titleEl = document.getElementById('lbTitle');
  const metaEl = document.getElementById('lbMeta');
  const spinner = document.getElementById('lbSpinner');
  const errBox = document.getElementById('lbError');
  const errText = document.getElementById('lbErrorText');
  const retryBtn = document.getElementById('lbRetryBtn');
  const closeBtn = document.getElementById('lbCloseBtn');
  const prevBtn = document.getElementById('lbPrevBtn');
  const nextBtn = document.getElementById('lbNextBtn');
  const zoomOutBtn = document.getElementById('lbZoomOutBtn');
  const zoomResetBtn = document.getElementById('lbZoomResetBtn');
  const zoomInBtn = document.getElementById('lbZoomInBtn');
  const hdBtn = document.getElementById('lbHdBtn');
  const saveBtn = document.getElementById('lbSaveBtn');

  let gallery = [];
  let index = 0;
  let useHd = false;
  let isOpen = false;

  // Transform state (relative to centered fitted image)
  let scale = 1;
  let tx = 0;
  let ty = 0;

  // Gesture state
  let mode = 'none'; // 'none' | 'pan' | 'pinch' | 'swipe'
  let startX = 0;
  let startY = 0;
  let startTx = 0;
  let startTy = 0;
  let startScale = 1;
  let pinchStartDist = 1;
  let pinchAnchorX = 0;
  let pinchAnchorY = 0;
  let lastTapAt = 0;
  let lastTapX = 0;
  let lastTapY = 0;
  let isMouseDown = false;
  let swipeDx = 0;
  let swipeDy = 0;

  function clamp(v, lo, hi) {
    return Math.max(lo, Math.min(hi, v));
  }

  function fittedSize() {
    const vw = viewport.clientWidth || window.innerWidth;
    const vh = viewport.clientHeight || window.innerHeight;
    const nw = img.naturalWidth || vw;
    const nh = img.naturalHeight || vh;
    const ratio = Math.min(vw / nw, vh / nh, 1);
    // Because max-width/max-height is 100%, small images keep natural size or fit
    const renderW = img.clientWidth || nw * ratio;
    const renderH = img.clientHeight || nh * ratio;
    return { vw, vh, rw: renderW, rh: renderH };
  }

  function clampPan() {
    const { vw, vh, rw, rh } = fittedSize();
    const maxX = Math.max(0, (rw * scale - vw) / 2);
    const maxY = Math.max(0, (rh * scale - vh) / 2);
    tx = clamp(tx, -maxX, maxX);
    ty = clamp(ty, -maxY, maxY);
  }

  function applyTransform(animate = false) {
    stage.style.transition = animate ? 'transform 0.18s cubic-bezier(0.22, 1, 0.36, 1)' : 'none';
    stage.style.transform = `translate3d(${tx.toFixed(1)}px, ${ty.toFixed(1)}px, 0) scale(${scale.toFixed(3)})`;
    zoomResetBtn.textContent = scale <= 1.02 ? '1×' : `${scale.toFixed(1)}×`;
  }

  function resetZoom(animate = false) {
    scale = 1;
    tx = 0;
    ty = 0;
    applyTransform(animate);
  }

  function zoomAt(targetScale, clientX, clientY, animate = true) {
    const next = clamp(targetScale, MIN_SCALE, MAX_SCALE);
    const rect = viewport.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const px = (clientX - cx - tx) / scale;
    const py = (clientY - cy - ty) / scale;
    scale = next;
    tx = clientX - cx - px * scale;
    ty = clientY - cy - py * scale;
    if (scale <= 1.02) {
      scale = 1;
      tx = 0;
      ty = 0;
    } else {
      clampPan();
    }
    applyTransform(animate);
  }

  function updateMeta() {
    const item = gallery[index];
    if (!item) return;
    titleEl.textContent = item.name || item.alt || 'รูปภาพ';
    const parts = [];
    if (gallery.length > 1) parts.push(`${index + 1}/${gallery.length}`);
    if (item.width && item.height) parts.push(`${item.width}×${item.height}`);
    if (item.orig_bytes) parts.push(formatBytes(item.orig_bytes));
    parts.push(useHd ? 'ต้นฉบับ HD' : 'ปรับแต่ง iOS');
    metaEl.textContent = parts.join(' · ');

    hdBtn.classList.toggle('active', useHd);
    hdBtn.textContent = useHd ? 'HD ✓' : item.orig_bytes ? `HD (${formatBytes(item.orig_bytes)})` : 'โหลด HD';
    prevBtn.hidden = gallery.length <= 1 || index <= 0;
    nextBtn.hidden = gallery.length <= 1 || index >= gallery.length - 1;
  }

  function loadCurrent() {
    const item = gallery[index];
    if (!item) return;
    resetZoom(false);
    errBox.hidden = true;
    spinner.hidden = false;
    updateMeta();

    const targetUrl = useHd ? item.orig_url : item.view_url;
    img.alt = item.alt || item.name || '';

    const onLoad = () => {
      if (!isOpen) return;
      spinner.hidden = true;
      errBox.hidden = true;
      clampPan();
      applyTransform(false);
    };
    const onError = () => {
      if (!isOpen) return;
      spinner.hidden = true;
      errText.textContent = useHd
        ? 'โหลดรูปต้นฉบับ HD ไม่สำเร็จ (ไฟล์อาจใหญ่เกินหน่วยความจำ iOS)'
        : 'โหลดรูปภาพไม่สำเร็จ ลองกดลองใหม่';
      errBox.hidden = false;
    };

    img.onload = onLoad;
    img.onerror = onError;
    // Bust src cleanly when toggling HD vs view
    if (img.getAttribute('src') === targetUrl && img.complete && img.naturalWidth > 0) {
      onLoad();
    } else {
      img.src = targetUrl;
    }
  }

  function open(items, startIndex = 0) {
    if (!Array.isArray(items) || items.length === 0) return;
    gallery = items;
    index = clamp(startIndex, 0, items.length - 1);
    useHd = false;
    isOpen = true;
    root.hidden = false;
    loadCurrent();
  }

  function close() {
    isOpen = false;
    root.hidden = true;
    img.onload = null;
    img.onerror = null;
    // Release decoded bitmap memory immediately so iOS WebKit stays lean!
    img.removeAttribute('src');
    resetZoom(false);
  }

  function step(delta) {
    const next = clamp(index + delta, 0, gallery.length - 1);
    if (next === index) return;
    index = next;
    useHd = false;
    loadCurrent();
  }

  function dist2(t1, t2) {
    return Math.hypot(t2.clientX - t1.clientX, t2.clientY - t1.clientY);
  }

  // CRITICAL iOS FIX: passive: false + preventDefault stops Safari zoom & pull-to-refresh completely.
  viewport.addEventListener('touchstart', (e) => {
    if (!isOpen) return;
    if (e.target.closest('button')) return;
    e.preventDefault();

    if (e.touches.length === 2) {
      mode = 'pinch';
      const t0 = e.touches[0];
      const t1 = e.touches[1];
      pinchStartDist = Math.max(10, dist2(t0, t1));
      startScale = scale;
      const rect = viewport.getBoundingClientRect();
      const cx = rect.left + rect.width / 2;
      const cy = rect.top + rect.height / 2;
      const midX = (t0.clientX + t1.clientX) / 2;
      const midY = (t0.clientY + t1.clientY) / 2;
      pinchAnchorX = (midX - cx - tx) / scale;
      pinchAnchorY = (midY - cy - ty) / scale;
      return;
    }

    if (e.touches.length === 1) {
      const t = e.touches[0];
      const now = Date.now();
      if (now - lastTapAt < 280 && Math.hypot(t.clientX - lastTapX, t.clientY - lastTapY) < 28) {
        // Double tap toggles 1x <-> 2.5x
        lastTapAt = 0;
        if (scale > 1.15) {
          resetZoom(true);
        } else {
          zoomAt(2.5, t.clientX, t.clientY, true);
        }
        return;
      }
      lastTapAt = now;
      lastTapX = t.clientX;
      lastTapY = t.clientY;

      startX = t.clientX;
      startY = t.clientY;
      startTx = tx;
      startTy = ty;
      swipeDx = 0;
      swipeDy = 0;
      mode = scale > 1.03 ? 'pan' : 'swipe';
    }
  }, { passive: false });

  viewport.addEventListener('touchmove', (e) => {
    if (!isOpen) return;
    e.preventDefault();

    if (mode === 'pinch' && e.touches.length === 2) {
      const t0 = e.touches[0];
      const t1 = e.touches[1];
      const d = Math.max(10, dist2(t0, t1));
      const rect = viewport.getBoundingClientRect();
      const cx = rect.left + rect.width / 2;
      const cy = rect.top + rect.height / 2;
      const midX = (t0.clientX + t1.clientX) / 2;
      const midY = (t0.clientY + t1.clientY) / 2;
      scale = clamp(startScale * (d / pinchStartDist), MIN_SCALE, MAX_SCALE);
      tx = midX - cx - pinchAnchorX * scale;
      ty = midY - cy - pinchAnchorY * scale;
      if (scale <= 1.02) {
        tx *= 0.2;
        ty *= 0.2;
      } else {
        clampPan();
      }
      applyTransform(false);
      return;
    }

    if (e.touches.length === 1 && mode === 'pan') {
      const t = e.touches[0];
      tx = startTx + (t.clientX - startX);
      ty = startTy + (t.clientY - startY);
      clampPan();
      applyTransform(false);
      return;
    }

    if (e.touches.length === 1 && mode === 'swipe') {
      const t = e.touches[0];
      swipeDx = t.clientX - startX;
      swipeDy = t.clientY - startY;
      // Preview subtle drag without moving Safari viewport
      if (Math.abs(swipeDy) > Math.abs(swipeDx) && swipeDy > 0) {
        tx = 0;
        ty = swipeDy * 0.45;
      } else {
        tx = swipeDx * 0.35;
        ty = 0;
      }
      applyTransform(false);
    }
  }, { passive: false });

  function finishTouch() {
    if (!isOpen) return;
    if (mode === 'pinch') {
      if (scale <= 1.05) {
        resetZoom(true);
      } else {
        clampPan();
        applyTransform(true);
      }
    } else if (mode === 'swipe') {
      if (swipeDy > 95 && Math.abs(swipeDy) > Math.abs(swipeDx) * 1.4) {
        close();
      } else if (swipeDx < -60 && Math.abs(swipeDx) > Math.abs(swipeDy) * 1.3 && index < gallery.length - 1) {
        step(1);
      } else if (swipeDx > 60 && Math.abs(swipeDx) > Math.abs(swipeDy) * 1.3 && index > 0) {
        step(-1);
      } else {
        resetZoom(true);
      }
    }
    mode = 'none';
  }

  viewport.addEventListener('touchend', (e) => {
    if (e.touches.length === 0) {
      finishTouch();
    } else if (e.touches.length === 1 && mode === 'pinch') {
      // Transition smoothly from pinch back to pan
      const t = e.touches[0];
      startX = t.clientX;
      startY = t.clientY;
      startTx = tx;
      startTy = ty;
      mode = scale > 1.03 ? 'pan' : 'none';
    }
  }, { passive: false });

  viewport.addEventListener('touchcancel', finishTouch, { passive: false });

  // Prevent gesture events specific to iOS WebKit
  ['gesturestart', 'gesturechange', 'gestureend'].forEach((evName) => {
    root.addEventListener(evName, (e) => {
      if (isOpen) e.preventDefault();
    }, { passive: false });
  });

  // Desktop mouse wheel + drag convenience
  viewport.addEventListener('wheel', (e) => {
    if (!isOpen) return;
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.25 : 0.8;
    zoomAt(scale * factor, e.clientX, e.clientY, false);
  }, { passive: false });

  viewport.addEventListener('mousedown', (e) => {
    if (!isOpen || e.target.closest('button') || scale <= 1.02) return;
    isMouseDown = true;
    startX = e.clientX;
    startY = e.clientY;
    startTx = tx;
    startTy = ty;
  });

  window.addEventListener('mousemove', (e) => {
    if (!isMouseDown || !isOpen) return;
    tx = startTx + (e.clientX - startX);
    ty = startTy + (e.clientY - startY);
    clampPan();
    applyTransform(false);
  });

  window.addEventListener('mouseup', () => {
    isMouseDown = false;
  });

  // Buttons
  closeBtn.addEventListener('click', close);
  prevBtn.addEventListener('click', () => step(-1));
  nextBtn.addEventListener('click', () => step(1));
  retryBtn.addEventListener('click', loadCurrent);

  zoomInBtn.addEventListener('click', () => {
    const r = viewport.getBoundingClientRect();
    zoomAt(scale * 1.5, r.left + r.width / 2, r.top + r.height / 2, true);
  });
  zoomOutBtn.addEventListener('click', () => {
    const r = viewport.getBoundingClientRect();
    zoomAt(scale / 1.5, r.left + r.width / 2, r.top + r.height / 2, true);
  });
  zoomResetBtn.addEventListener('click', () => resetZoom(true));

  hdBtn.addEventListener('click', () => {
    const item = gallery[index];
    if (!item) return;
    useHd = !useHd;
    if (useHd && item.orig_bytes > 6 * 1024 * 1024) {
      onToast?.(`กำลังโหลดต้นฉบับขนาดใหญ่ (${formatBytes(item.orig_bytes)})`);
    }
    loadCurrent();
  });

  saveBtn.addEventListener('click', async () => {
    const item = gallery[index];
    if (!item) return;
    try {
      const resp = await fetch(item.orig_url, { credentials: 'same-origin' });
      if (!resp.ok) throw new Error('download failed');
      const blob = await resp.blob();
      const file = new File([blob], item.name || 'image.png', { type: blob.type || item.mime || 'image/png' });
      if (navigator.canShare && navigator.canShare({ files: [file] })) {
        await navigator.share({ files: [file], title: item.name || 'Antigravity Image' });
        return;
      }
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = item.name || 'image.png';
      document.body.appendChild(a);
      a.click();
      setTimeout(() => {
        URL.revokeObjectURL(a.href);
        a.remove();
      }, 1500);
      onToast?.('ดาวน์โหลดรูปแล้ว');
    } catch {
      onToast?.('บันทึกไม่สำเร็จ');
    }
  });

  window.addEventListener('keydown', (e) => {
    if (!isOpen) return;
    if (e.key === 'Escape') close();
    if (e.key === 'ArrowLeft') step(-1);
    if (e.key === 'ArrowRight') step(1);
    if (e.key === '+' || e.key === '=') {
      const r = viewport.getBoundingClientRect();
      zoomAt(scale * 1.4, r.left + r.width / 2, r.top + r.height / 2, true);
    }
    if (e.key === '-') {
      const r = viewport.getBoundingClientRect();
      zoomAt(scale / 1.4, r.left + r.width / 2, r.top + r.height / 2, true);
    }
  });

  return { open, close };
}
