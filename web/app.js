import { escapeHtml, formatBytes, renderMarkdown } from './markdown.js';
import { createImageViewer } from './viewer.js';

// ---- Preferences ----
const PREFS_KEY = 'ag_mobile_prefs_v1';
function loadPrefs() {
  try {
    return JSON.parse(localStorage.getItem(PREFS_KEY) || '{}');
  } catch {
    return {};
  }
}
function savePrefs(p) {
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(p));
  } catch {}
}

const prefs = {
  theme: loadPrefs().theme || (window.matchMedia?.('(prefers-color-scheme: light)').matches ? 'light' : 'dark'),
  pageSize: Number(loadPrefs().pageSize) || 25,
  showThinking: loadPrefs().showThinking !== false,
  model: loadPrefs().model || '',
  modelLabel: loadPrefs().modelLabel || 'ค่าเริ่มต้น',
  mode: loadPrefs().mode || '',
  workdir: loadPrefs().workdir || '',
};

function applyTheme() {
  document.documentElement.dataset.theme = prefs.theme;
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.setAttribute('content', prefs.theme === 'light' ? '#f7f9fa' : '#0e1419');
  const chk = document.getElementById('lightThemeCheck');
  if (chk) chk.checked = prefs.theme === 'light';
}
applyTheme();

// ---- State ----
const state = {
  authed: false,
  agyAvailable: false,
  serverVersion: '',
  defaultWorkdir: '',
  conversations: [],
  convTotal: 0,
  convOffset: 0,
  convHasMore: false,
  convQuery: '',
  currentConvId: null,
  currentConvTitle: '',
  messages: [],
  seenSteps: new Set(),
  oldestStepIndex: null,
  latestStepIndex: null,
  remainingCount: 0,
  hasMoreOlder: false,
  isLoadingOlder: false,
  convEventSource: null,
  activeRunId: null,
  activeRunSource: null,
  models: [],
  artifacts: [],
  artifactTab: 'images',
  unreadBelow: false,
};

// ---- Elements ----
const el = (id) => document.getElementById(id);
const toastEl = el('toast');
let toastTimer = null;
function toast(msg, ms = 2400) {
  toastEl.textContent = msg;
  toastEl.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { toastEl.hidden = true; }, ms);
}

const viewer = createImageViewer({ onToast: toast });

// ---- API Helper ----
async function api(path, opts = {}) {
  const resp = await fetch(path, {
    credentials: 'same-origin',
    headers: {
      ...(opts.body ? { 'Content-Type': 'application/json' } : {}),
      ...(opts.headers || {}),
    },
    ...opts,
  });
  if (resp.status === 401 && path !== '/api/auth/login' && path !== '/api/health') {
    showAuth();
    throw new Error('Unauthorized');
  }
  return resp;
}

function showAuth() {
  state.authed = false;
  closeConvStream();
  el('appShell').hidden = true;
  el('authView').hidden = false;
  setTimeout(() => el('pinInput').focus(), 60);
}

function showApp() {
  state.authed = true;
  el('authView').hidden = true;
  el('appShell').hidden = false;
  updateComposerMeta();
}

function switchView(name) {
  const isChat = name === 'chat';
  el('listView').classList.toggle('active', !isChat);
  el('chatView').classList.toggle('active', isChat);
}

function formatRelTime(ms) {
  if (!ms) return '';
  const diff = Math.max(0, Date.now() - ms);
  const mins = Math.floor(diff / 60000);
  if (mins < 1) return 'เมื่อกี้';
  if (mins < 60) return `${mins} นาทีที่แล้ว`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs} ชม.ที่แล้ว`;
  const days = Math.floor(hrs / 24);
  if (days < 7) return `${days} วันที่แล้ว`;
  const d = new Date(ms);
  return `${d.getDate()}/${d.getMonth() + 1}`;
}

function formatClock(iso) {
  if (!iso) return '';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return d.toLocaleTimeString('th-TH', { hour: '2-digit', minute: '2-digit' });
}

// ---- Boot & Auth ----
async function boot() {
  if ('serviceWorker' in navigator) {
    navigator.serviceWorker.register('/sw.js').catch(() => {});
  }
  try {
    const resp = await api('/api/health');
    const data = await resp.json();
    state.agyAvailable = !!data.agy_available;
    state.serverVersion = data.version || '';
    state.defaultWorkdir = data.default_workdir || '';
    if (!prefs.workdir && state.defaultWorkdir) {
      prefs.workdir = state.defaultWorkdir;
    }
    el('workdirInput').value = prefs.workdir;
    el('pageSizeSelect').value = String(prefs.pageSize);
    el('showThinkingCheck').checked = prefs.showThinking;
    el('modeSelect').value = prefs.mode;
    renderServerInfo();

    if (data.authenticated) {
      showApp();
      await Promise.all([loadConversations(true), loadModels()]);
    } else {
      showAuth();
    }
  } catch {
    showAuth();
    el('loginError').textContent = 'เชื่อมต่อเซิร์ฟเวอร์ไม่ได้';
  }
}

function renderServerInfo() {
  el('serverInfoBox').innerHTML = `
    <div>เวอร์ชันเซิร์ฟเวอร์: <strong>Rust v${escapeHtml(state.serverVersion || '0.1.0')}</strong></div>
    <div>สถานะ agy CLI: <strong>${state.agyAvailable ? 'พร้อมส่งคำสั่ง' : 'ไม่พบไฟล์ agy.exe'}</strong></div>
    <div>โฟลเดอร์เริ่มต้น: <code>${escapeHtml(state.defaultWorkdir || '-')}</code></div>
  `;
}

el('loginForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  const pin = el('pinInput').value.trim();
  const errEl = el('loginError');
  errEl.textContent = '';
  el('loginBtn').disabled = true;
  try {
    const resp = await api('/api/auth/login', {
      method: 'POST',
      body: JSON.stringify({ pin }),
    });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      errEl.textContent = data.error || 'รหัส PIN ไม่ถูกต้อง';
      return;
    }
    el('pinInput').value = '';
    const h = await (await api('/api/health')).json();
    state.agyAvailable = !!h.agy_available;
    state.defaultWorkdir = h.default_workdir || '';
    if (!prefs.workdir && state.defaultWorkdir) {
      prefs.workdir = state.defaultWorkdir;
      el('workdirInput').value = prefs.workdir;
    }
    renderServerInfo();
    showApp();
    await Promise.all([loadConversations(true), loadModels()]);
  } catch {
    errEl.textContent = 'เข้าสู่ระบบไม่สำเร็จ';
  } finally {
    el('loginBtn').disabled = false;
  }
});

// ---- Conversations List ----
async function loadConversations(reset = false) {
  if (reset) {
    state.convOffset = 0;
    state.conversations = [];
    el('convListStatus').textContent = 'กำลังโหลด...';
  }
  const params = new URLSearchParams({
    offset: String(state.convOffset),
    limit: '30',
  });
  if (state.convQuery) params.set('q', state.convQuery);
  try {
    const resp = await api(`/api/conversations?${params}`);
    const data = await resp.json();
    state.convTotal = data.total || 0;
    state.convHasMore = !!data.has_more;
    if (reset) {
      state.conversations = data.conversations || [];
    } else {
      state.conversations.push(...(data.conversations || []));
    }
    state.convOffset = state.conversations.length;
    renderConversations();
  } catch (err) {
    if (err.message !== 'Unauthorized') {
      el('convListStatus').textContent = 'โหลดรายการแชทไม่สำเร็จ';
    }
  }
}

function renderConversations() {
  el('convListStatus').textContent = state.convTotal
    ? `พบ ${state.convTotal} บทสนทนา (แสดง ${state.conversations.length})`
    : 'ไม่พบบทสนทนา';
  const box = el('convItems');
  if (!state.conversations.length) {
    box.innerHTML = '<div class="empty-state">ไม่มีบทสนทนาที่ตรงกับการค้นหา</div>';
    el('loadMoreConvsBtn').hidden = true;
    return;
  }
  box.innerHTML = state.conversations.map((c) => {
    const chips = [];
    if (c.image_count > 0) chips.push(`<span class="meta-chip">รูป ${c.image_count}</span>`);
    if (c.artifact_count > 0) chips.push(`<span class="meta-chip">ไฟล์ ${c.artifact_count}</span>`);
    return `
      <button class="conv-item" type="button" data-conv-id="${escapeHtml(c.id)}">
        <div class="conv-row-top">
          <div class="conv-title">${escapeHtml(c.title)}</div>
          <div class="conv-time">${escapeHtml(formatRelTime(c.updated_ms))}</div>
        </div>
        ${c.preview ? `<div class="conv-preview">${escapeHtml(c.preview)}</div>` : ''}
        ${chips.length ? `<div class="conv-chips">${chips.join('')}</div>` : ''}
      </button>
    `;
  }).join('');
  el('loadMoreConvsBtn').hidden = !state.convHasMore;
}

el('convItems').addEventListener('click', (e) => {
  const btn = e.target.closest('.conv-item');
  if (!btn) return;
  openConversation(btn.dataset.convId);
});

let searchTimer = null;
el('convSearchInput').addEventListener('input', (e) => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => {
    state.convQuery = e.target.value.trim();
    loadConversations(true);
  }, 240);
});

el('refreshConvsBtn').addEventListener('click', () => loadConversations(true));
el('loadMoreConvsBtn').addEventListener('click', () => loadConversations(false));

el('newChatBtn').addEventListener('click', () => {
  closeConvStream();
  state.currentConvId = null;
  state.currentConvTitle = 'แชทใหม่';
  state.messages = [];
  state.seenSteps.clear();
  state.oldestStepIndex = null;
  state.latestStepIndex = null;
  state.hasMoreOlder = false;
  state.remainingCount = 0;
  el('chatTitle').textContent = 'แชทใหม่ (agy CLI)';
  el('chatSubtitle').textContent = 'พิมพ์คำสั่งด้านล่างเพื่อเริ่มบทสนทนาใหม่';
  el('artifactBadge').hidden = true;
  el('olderBar').hidden = true;
  el('jumpBottomBtn').hidden = true;
  el('liveRunPanel').hidden = true;
  el('messagesList').innerHTML = '<div class="empty-state">เริ่มแชทใหม่ผ่าน agy CLI ได้ทันที</div>';
  switchView('chat');
  setTimeout(() => el('promptInput').focus(), 180);
});

// ---- Chat View & Exact Step-by-Step Pagination ----
function closeConvStream() {
  if (state.convEventSource) {
    state.convEventSource.close();
    state.convEventSource = null;
  }
}

function openConvStream(convId) {
  closeConvStream();
  const es = new EventSource(`/api/conversations/${encodeURIComponent(convId)}/stream`);
  es.addEventListener('updated', () => {
    if (state.currentConvId !== convId) return;
    fetchNewTailMessages(convId);
  });
  state.convEventSource = es;
}

async function openConversation(convId) {
  closeConvStream();
  state.currentConvId = convId;
  state.messages = [];
  state.seenSteps.clear();
  state.oldestStepIndex = null;
  state.latestStepIndex = null;
  state.hasMoreOlder = false;
  state.remainingCount = 0;
  state.isLoadingOlder = false;
  state.unreadBelow = false;

  el('chatTitle').textContent = 'กำลังโหลด...';
  el('chatSubtitle').textContent = convId.slice(0, 8);
  el('messagesList').innerHTML = '<div class="empty-state">กำลังโหลดข้อความล่าสุด...</div>';
  el('olderBar').hidden = true;
  el('jumpBottomBtn').hidden = true;
  el('liveRunPanel').hidden = true;
  switchView('chat');

  try {
    const resp = await api(`/api/conversations/${encodeURIComponent(convId)}/messages?limit=${prefs.pageSize}`);
    if (!resp.ok) throw new Error('load failed');
    const page = await resp.json();
    if (state.currentConvId !== convId) return;

    state.currentConvTitle = page.title || convId;
    el('chatTitle').textContent = state.currentConvTitle;
    el('chatSubtitle').textContent = `ทั้งหมด ${page.total_count} ข้อความ`;
    updateArtifactBadge(page.artifact_count || 0);

    state.messages = page.messages || [];
    for (const m of state.messages) state.seenSteps.add(m.seq);
    state.oldestStepIndex = page.oldest_step_index;
    state.latestStepIndex = page.latest_step_index;
    state.hasMoreOlder = !!page.has_more;
    state.remainingCount = page.remaining_count || 0;

    renderAllMessages();
    updateOlderButton();
    requestAnimationFrame(() => scrollToBottom(false));
    openConvStream(convId);
  } catch (err) {
    if (err.message !== 'Unauthorized') {
      el('messagesList').innerHTML = '<div class="empty-state">โหลดแชทไม่สำเร็จ</div>';
    }
  }
}

function updateArtifactBadge(count) {
  const b = el('artifactBadge');
  b.textContent = String(count);
  b.hidden = count <= 0;
}

function updateOlderButton() {
  const bar = el('olderBar');
  const btn = el('loadOlderBtn');
  if (!state.hasMoreOlder || state.oldestStepIndex === null) {
    bar.hidden = true;
    return;
  }
  bar.hidden = false;
  btn.disabled = state.isLoadingOlder;
  if (state.isLoadingOlder) {
    btn.textContent = 'กำลังโหลดข้อความเก่า...';
  } else {
    const nextBatch = Math.min(prefs.pageSize, state.remainingCount || prefs.pageSize);
    btn.textContent = `โหลดข้อความเก่าเพิ่ม (${nextBatch} จากเหลือ ${state.remainingCount})`;
  }
}

// Strict MANUAL discrete pagination — NEVER auto-triggers on scroll!
el('loadOlderBtn').addEventListener('click', async () => {
  if (!state.currentConvId || state.isLoadingOlder || !state.hasMoreOlder || state.oldestStepIndex === null) {
    return;
  }
  state.isLoadingOlder = true;
  updateOlderButton();

  const convId = state.currentConvId;
  const cursor = state.oldestStepIndex;
  const scroller = el('messagesScroll');
  const list = el('messagesList');

  try {
    const resp = await api(
      `/api/conversations/${encodeURIComponent(convId)}/messages?before=${encodeURIComponent(cursor)}&limit=${prefs.pageSize}`
    );
    if (!resp.ok) throw new Error('load older failed');
    const page = await resp.json();
    if (state.currentConvId !== convId) return;

    const fresh = (page.messages || []).filter((m) => !state.seenSteps.has(m.seq));
    if (fresh.length === 0) {
      state.hasMoreOlder = !!page.has_more && page.oldest_step_index !== cursor;
      state.remainingCount = page.remaining_count || 0;
      return;
    }

    // Snapshot exact scroll metrics right BEFORE DOM prepend!
    const prevHeight = scroller.scrollHeight;
    const prevTop = scroller.scrollTop;

    for (const m of fresh) state.seenSteps.add(m.seq);
    state.messages = [...fresh, ...state.messages];
    state.oldestStepIndex = page.oldest_step_index;
    state.hasMoreOlder = !!page.has_more;
    state.remainingCount = page.remaining_count || 0;

    const frag = document.createDocumentFragment();
    for (const m of fresh) {
      frag.appendChild(createMessageNode(m));
    }
    list.prepend(frag);

    // Restore exact pixel anchor immediately + reinforce on next frame (iOS Safari safe!)
    const delta = scroller.scrollHeight - prevHeight;
    scroller.scrollTop = prevTop + delta;
    requestAnimationFrame(() => {
      const delta2 = scroller.scrollHeight - prevHeight;
      scroller.scrollTop = prevTop + delta2;
    });
  } catch (err) {
    if (err.message !== 'Unauthorized') toast('โหลดข้อความเก่าไม่สำเร็จ');
  } finally {
    state.isLoadingOlder = false;
    updateOlderButton();
  }
});

async function fetchNewTailMessages(convId) {
  if (state.latestStepIndex === null) {
    openConversation(convId);
    return;
  }
  const scroller = el('messagesScroll');
  const distFromBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight;
  const nearBottom = distFromBottom < 120;

  try {
    const resp = await api(
      `/api/conversations/${encodeURIComponent(convId)}/messages?after=${encodeURIComponent(state.latestStepIndex)}&limit=50`
    );
    if (!resp.ok) return;
    const page = await resp.json();
    if (state.currentConvId !== convId) return;

    const fresh = (page.messages || []).filter((m) => !state.seenSteps.has(m.seq));
    if (!fresh.length) return;
    for (const m of fresh) state.seenSteps.add(m.seq);
    state.messages.push(...fresh);
    state.latestStepIndex = page.latest_step_index;
    el('chatSubtitle').textContent = `ทั้งหมด ${page.total_count} ข้อความ`;
    updateArtifactBadge(page.artifact_count || 0);

    const frag = document.createDocumentFragment();
    for (const m of fresh) frag.appendChild(createMessageNode(m));
    el('messagesList').appendChild(frag);

    if (nearBottom) {
      requestAnimationFrame(() => scrollToBottom(true));
    } else {
      state.unreadBelow = true;
      el('jumpBottomBtn').hidden = false;
    }
  } catch {}
}

function scrollToBottom(smooth = false) {
  const s = el('messagesScroll');
  s.scrollTo({ top: s.scrollHeight, behavior: smooth ? 'smooth' : 'auto' });
  state.unreadBelow = false;
  el('jumpBottomBtn').hidden = true;
}

el('messagesScroll').addEventListener('scroll', () => {
  const s = el('messagesScroll');
  const dist = s.scrollHeight - s.scrollTop - s.clientHeight;
  if (dist < 100) {
    state.unreadBelow = false;
    el('jumpBottomBtn').hidden = true;
  } else if (dist > 480) {
    el('jumpBottomBtn').hidden = false;
  }
}, { passive: true });

el('jumpBottomBtn').addEventListener('click', () => scrollToBottom(true));

// ---- Rendering Messages & Images ----
function createMessageNode(m) {
  const wrap = document.createElement('article');
  wrap.className = `msg msg-${m.role}`;
  wrap.dataset.seq = String(m.seq);
  wrap.dataset.step = String(m.step_index);

  const roleLabel = m.role === 'user'
    ? 'คุณ'
    : m.role === 'assistant'
      ? (m.model ? `AI · ${m.model}` : 'AI')
      : m.role === 'tool_media'
        ? 'รูปจากเครื่องมือ'
        : 'ระบบ';

  const clock = formatClock(m.created_at);
  let inner = `<div class="msg-header"><span class="msg-role-tag">${escapeHtml(roleLabel)}</span><span>${escapeHtml(clock)}</span></div>`;
  inner += '<div class="msg-bubble">';

  if (prefs.showThinking && m.thinking) {
    inner += `<details class="fold"><summary>ความคิด (${m.thinking.length.toLocaleString()} ตัวอักษร)</summary><div class="fold-body">${escapeHtml(m.thinking)}</div></details>`;
  }

  if (Array.isArray(m.tool_calls) && m.tool_calls.length > 0) {
    const rows = m.tool_calls.map((tc) => `
      <div class="tool-row">
        <span class="tool-name">${escapeHtml(tc.name)}</span>
        <span class="tool-summary">${escapeHtml(tc.summary || '')}</span>
      </div>
    `).join('');
    inner += `<details class="fold"><summary>เรียกใช้เครื่องมือ ${m.tool_calls.length} รายการ</summary><div class="fold-body"><div class="tool-list">${rows}</div></div></details>`;
  }

  if (m.text) {
    inner += `<div class="md-body">${renderMarkdown(m.text)}</div>`;
  }

  if (Array.isArray(m.images) && m.images.length > 0) {
    const gridCls = m.images.length === 1 ? 'img-grid single' : 'img-grid';
    inner += `<div class="${gridCls}">`;
    m.images.forEach((im, idx) => {
      const dims = im.width && im.height ? `${im.width}×${im.height}` : '';
      const sz = im.orig_bytes ? formatBytes(im.orig_bytes) : '';
      const badge = [dims, sz].filter(Boolean).join(' · ');
      inner += `
        <button class="img-card" type="button" data-seq="${m.seq}" data-img-idx="${idx}" aria-label="ดูรูป ${escapeHtml(im.name)}">
          <img src="${escapeHtml(im.thumb_url)}" alt="${escapeHtml(im.alt || im.name)}" loading="lazy" decoding="async" />
          <div class="img-card-meta">
            <span class="img-card-name">${escapeHtml(im.name)}</span>
            <span>${escapeHtml(badge)}</span>
          </div>
        </button>
      `;
    });
    inner += '</div>';
  }

  if (Array.isArray(m.missing_images) && m.missing_images.length > 0) {
    for (const mp of m.missing_images) {
      const base = mp.split(/[/\\]/).pop() || mp;
      inner += `<div class="img-missing">ไม่พบไฟล์รูปบนเครื่อง: ${escapeHtml(base)}</div>`;
    }
  }

  inner += '</div>';
  wrap.innerHTML = inner;
  return wrap;
}

function renderAllMessages() {
  const list = el('messagesList');
  if (!state.messages.length) {
    list.innerHTML = '<div class="empty-state">ยังไม่มีข้อความในบทสนทนานี้</div>';
    return;
  }
  const frag = document.createDocumentFragment();
  for (const m of state.messages) frag.appendChild(createMessageNode(m));
  list.innerHTML = '';
  list.appendChild(frag);
}

// Click delegation for images (opens full conversation image gallery!) & code copy
el('messagesList').addEventListener('click', async (e) => {
  const copyBtn = e.target.closest('[data-copy-code]');
  if (copyBtn) {
    const code = copyBtn.closest('.code-block')?.querySelector('code')?.textContent || '';
    try {
      await navigator.clipboard.writeText(code);
      copyBtn.textContent = 'คัดลอกแล้ว';
      setTimeout(() => { copyBtn.textContent = 'คัดลอก'; }, 1500);
    } catch {
      toast('คัดลอกไม่ได้');
    }
    return;
  }

  const card = e.target.closest('.img-card');
  if (card) {
    const seq = Number(card.dataset.seq);
    const localIdx = Number(card.dataset.imgIdx);
    const allImgs = [];
    let targetGlobal = 0;
    for (const m of state.messages) {
      if (!Array.isArray(m.images)) continue;
      m.images.forEach((im, idx) => {
        if (m.seq === seq && idx === localIdx) targetGlobal = allImgs.length;
        allImgs.push(im);
      });
    }
    if (allImgs.length) viewer.open(allImgs, targetGlobal);
  }
});

// Retry gracefully if any lazy thumbnail fails temporarily
el('messagesList').addEventListener('error', (e) => {
  if (e.target.tagName !== 'IMG') return;
  const img = e.target;
  if (img.dataset.retried) return;
  img.dataset.retried = '1';
  const cur = img.getAttribute('src') || '';
  img.src = cur + (cur.includes('?') ? '&' : '?') + 'r=' + Date.now();
}, true);

el('backToListBtn').addEventListener('click', () => {
  closeConvStream();
  switchView('list');
});

// ---- Artifacts Drawer ----
async function openArtifacts() {
  if (!state.currentConvId) {
    toast('เปิดแชทก่อนดูไฟล์แนบ');
    return;
  }
  el('artifactsSheet').hidden = false;
  el('artifactsBody').innerHTML = '<div class="empty-state">กำลังโหลดรายการไฟล์...</div>';
  try {
    const resp = await api(`/api/conversations/${encodeURIComponent(state.currentConvId)}/artifacts`);
    const data = await resp.json();
    state.artifacts = data.artifacts || [];
    updateArtifactBadge(state.artifacts.length);
    renderArtifacts();
  } catch {
    el('artifactsBody').innerHTML = '<div class="empty-state">โหลดไฟล์ไม่สำเร็จ</div>';
  }
}

function renderArtifacts() {
  const body = el('artifactsBody');
  const isImg = state.artifactTab === 'images';
  const filtered = state.artifacts.filter((a) => isImg ? a.is_image : !a.is_image);
  if (!filtered.length) {
    body.innerHTML = `<div class="empty-state">${isImg ? 'ไม่มีรูปภาพในโฟลเดอร์แชทนี้' : 'ไม่มีเอกสารหรือไฟล์อื่น'}</div>`;
    return;
  }
  if (isImg) {
    body.innerHTML = `<div class="artifact-grid">${filtered.map((a, i) => `
      <button class="img-card" type="button" data-art-img="${i}">
        <img src="${escapeHtml(a.thumb_url)}" alt="${escapeHtml(a.name)}" loading="lazy" />
        <div class="img-card-meta">
          <span class="img-card-name">${escapeHtml(a.name)}</span>
          <span>${escapeHtml(formatBytes(a.size_bytes))}</span>
        </div>
      </button>
    `).join('')}</div>`;
  } else {
    body.innerHTML = filtered.map((a) => `
      <button class="doc-item" type="button" data-art-doc="${escapeHtml(a.view_url)}" data-art-name="${escapeHtml(a.name)}" data-art-md="${a.is_markdown ? '1' : '0'}">
        <span class="doc-item-name">${escapeHtml(a.rel_path)}</span>
        <span class="doc-item-meta">${escapeHtml(formatBytes(a.size_bytes))}</span>
      </button>
    `).join('');
  }
}

el('openArtifactsBtn').addEventListener('click', openArtifacts);
el('closeArtifactsBtn').addEventListener('click', () => { el('artifactsSheet').hidden = true; });
el('artifactsSheet').addEventListener('click', (e) => {
  if (e.target === el('artifactsSheet')) el('artifactsSheet').hidden = true;
});
document.querySelectorAll('.sheet-tab').forEach((tab) => {
  tab.addEventListener('click', () => {
    document.querySelectorAll('.sheet-tab').forEach((t) => t.classList.remove('active'));
    tab.classList.add('active');
    state.artifactTab = tab.dataset.tab;
    renderArtifacts();
  });
});

el('artifactsBody').addEventListener('click', async (e) => {
  const imgBtn = e.target.closest('[data-art-img]');
  if (imgBtn) {
    const imgs = state.artifacts.filter((a) => a.is_image).map((a) => ({
      name: a.name,
      alt: a.rel_path,
      orig_bytes: a.size_bytes,
      thumb_url: a.thumb_url,
      view_url: a.view_url,
      orig_url: a.orig_url,
    }));
    viewer.open(imgs, Number(imgBtn.dataset.artImg));
    return;
  }
  const docBtn = e.target.closest('[data-art-doc]');
  if (docBtn) {
    const url = docBtn.dataset.artDoc;
    const name = docBtn.dataset.artName;
    const isMd = docBtn.dataset.artMd === '1';
    el('docModalTitle').textContent = name;
    el('docModalBody').innerHTML = '<div class="empty-state">กำลังอ่านไฟล์...</div>';
    el('docModal').hidden = false;
    try {
      const resp = await api(url);
      const txt = await resp.text();
      if (isMd) {
        el('docModalBody').innerHTML = `<div class="md-body">${renderMarkdown(txt)}</div>`;
      } else {
        el('docModalBody').innerHTML = `<div class="code-block"><pre><code>${escapeHtml(txt)}</code></pre></div>`;
      }
    } catch {
      el('docModalBody').innerHTML = '<div class="empty-state">อ่านไฟล์ไม่สำเร็จ</div>';
    }
  }
});

el('closeDocModalBtn').addEventListener('click', () => { el('docModal').hidden = true; });
el('docModal').addEventListener('click', (e) => {
  if (e.target === el('docModal')) el('docModal').hidden = true;
});

// ---- Model Picker & Sending Prompts via agy CLI ----
async function loadModels() {
  try {
    const resp = await api('/api/models');
    const data = await resp.json();
    state.models = data.models || [];
    state.agyAvailable = !!data.agy_available;
  } catch {}
}

function updateComposerMeta() {
  el('modelChipBtn').textContent = `โมเดล: ${prefs.modelLabel || 'ค่าเริ่มต้น'}`;
  el('modeSelect').value = prefs.mode;
  el('sendBtn').disabled = !state.agyAvailable;
}

el('modelChipBtn').addEventListener('click', () => {
  const body = el('modelListBody');
  const rows = [
    `<button class="model-row ${!prefs.model ? 'selected' : ''}" type="button" data-model-id="" data-model-label="ค่าเริ่มต้น"><span>ค่าเริ่มต้นของ agy CLI</span><span>${!prefs.model ? '✓' : ''}</span></button>`,
    ...state.models.map((m) => `
      <button class="model-row ${prefs.model === m.id ? 'selected' : ''}" type="button" data-model-id="${escapeHtml(m.id)}" data-model-label="${escapeHtml(m.label)}">
        <span>${escapeHtml(m.label)}</span>
        <span class="doc-item-meta">${escapeHtml(m.id)}</span>
      </button>
    `),
  ];
  body.innerHTML = rows.join('') || '<div class="empty-state">ไม่พบรายการโมเดล</div>';
  el('modelSheet').hidden = false;
});

el('modelListBody').addEventListener('click', (e) => {
  const row = e.target.closest('.model-row');
  if (!row) return;
  prefs.model = row.dataset.modelId;
  prefs.modelLabel = row.dataset.modelLabel;
  savePrefs(prefs);
  updateComposerMeta();
  el('modelSheet').hidden = true;
});

el('closeModelSheetBtn').addEventListener('click', () => { el('modelSheet').hidden = true; });
el('modelSheet').addEventListener('click', (e) => {
  if (e.target === el('modelSheet')) el('modelSheet').hidden = true;
});

el('modeSelect').addEventListener('change', (e) => {
  prefs.mode = e.target.value;
  savePrefs(prefs);
});

const promptInput = el('promptInput');
promptInput.addEventListener('input', () => {
  promptInput.style.height = 'auto';
  promptInput.style.height = Math.min(120, promptInput.scrollHeight) + 'px';
});

function setRunningUi(running, label = '') {
  el('sendBtn').hidden = running;
  el('stopRunBtn').hidden = !running;
  const pill = el('runStatePill');
  if (label) {
    pill.textContent = label;
    pill.hidden = false;
  } else {
    pill.hidden = true;
  }
}

el('stopRunBtn').addEventListener('click', async () => {
  if (!state.activeRunId) return;
  try {
    await api(`/api/runs/${encodeURIComponent(state.activeRunId)}/stop`, { method: 'POST' });
    toast('กำลังหยุดการทำงาน...');
  } catch {}
});

el('composerForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  if (!state.agyAvailable) {
    toast('ไม่พบ agy.exe บนเครื่อง PC');
    return;
  }
  const prompt = promptInput.value.trim();
  if (!prompt || state.activeRunId) return;

  const panel = el('liveRunPanel');
  panel.hidden = false;
  panel.innerHTML = `<div class="live-run-head"><span>กำลังส่งคำสั่งผ่าน agy CLI...</span></div><div class="md-body"><p>${escapeHtml(prompt)}</p></div>`;
  setRunningUi(true, 'กำลังเริ่ม...');
  promptInput.value = '';
  promptInput.style.height = 'auto';
  scrollToBottom(true);

  try {
    const resp = await api('/api/prompt', {
      method: 'POST',
      body: JSON.stringify({
        conversation_id: state.currentConvId,
        prompt,
        model: prefs.model || null,
        mode: prefs.mode || null,
        workdir: prefs.workdir || null,
      }),
    });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      throw new Error(data.error || 'ส่งคำสั่งไม่สำเร็จ');
    }
    state.activeRunId = data.run_id;
    streamRun(data.run_id);
  } catch (err) {
    setRunningUi(false, '');
    panel.innerHTML = `<div class="live-run-head"><span>เกิดข้อผิดพลาด</span></div><p>${escapeHtml(err.message)}</p>`;
  }
});

function streamRun(runId) {
  if (state.activeRunSource) state.activeRunSource.close();
  const es = new EventSource(`/api/runs/${encodeURIComponent(runId)}/stream`);
  state.activeRunSource = es;
  const panel = el('liveRunPanel');
  let streamText = '';
  let targetConv = state.currentConvId;

  const updatePanel = (heading) => {
    panel.hidden = false;
    panel.innerHTML = `
      <div class="live-run-head"><span>${escapeHtml(heading)}</span></div>
      <div class="md-body">${streamText ? renderMarkdown(streamText) : '<p>กำลังคิดและดำเนินการ...</p>'}</div>
    `;
  };

  es.addEventListener('init', (e) => {
    const ev = JSON.parse(e.data);
    if (ev.conversation_id) {
      targetConv = ev.conversation_id;
      if (!state.currentConvId) {
        state.currentConvId = targetConv;
        el('chatSubtitle').textContent = targetConv.slice(0, 8);
      }
    }
    setRunningUi(true, 'กำลังทำงาน');
    updatePanel('AI กำลังทำงาน...');
  });

  es.addEventListener('step_update', (e) => {
    const ev = JSON.parse(e.data);
    const su = ev.data?.step_update || {};
    if (su.conversation_id) targetConv = su.conversation_id;
    if (su.text_delta) {
      streamText += su.text_delta;
      updatePanel('AI กำลังตอบ...');
    } else if (su.step_type) {
      setRunningUi(true, su.step_type);
    }
  });

  es.addEventListener('result', (e) => {
    const ev = JSON.parse(e.data);
    const res = ev.data?.result || {};
    if (res.response && !streamText) streamText = res.response;
    updatePanel('เสร็จสิ้น');
  });

  const finish = async (label, reloadConv) => {
    es.close();
    state.activeRunSource = null;
    state.activeRunId = null;
    setRunningUi(false, '');
    if (reloadConv && targetConv) {
      panel.hidden = true;
      await openConversation(targetConv);
      loadConversations(true);
    } else {
      updatePanel(label);
    }
  };

  es.addEventListener('done', () => finish('เสร็จสิ้น', true));
  es.addEventListener('stopped', () => finish('หยุดการทำงานแล้ว', false));
  es.addEventListener('error', (e) => {
    let msg = 'เกิดข้อผิดพลาดในการรัน agy';
    try {
      const ev = JSON.parse(e.data);
      if (ev.data?.message) msg = ev.data.message;
    } catch {}
    streamText = streamText || msg;
    finish('ผิดพลาด', false);
  });
}

// ---- Settings & Theme ----
el('themeToggleBtn').addEventListener('click', () => {
  prefs.theme = prefs.theme === 'light' ? 'dark' : 'light';
  savePrefs(prefs);
  applyTheme();
});

el('openSettingsBtn').addEventListener('click', () => {
  renderServerInfo();
  el('settingsSheet').hidden = false;
});
el('closeSettingsBtn').addEventListener('click', () => { el('settingsSheet').hidden = true; });
el('settingsSheet').addEventListener('click', (e) => {
  if (e.target === el('settingsSheet')) el('settingsSheet').hidden = true;
});

el('workdirInput').addEventListener('change', (e) => {
  prefs.workdir = e.target.value.trim();
  savePrefs(prefs);
});
el('pageSizeSelect').addEventListener('change', (e) => {
  prefs.pageSize = Number(e.target.value) || 25;
  savePrefs(prefs);
  updateOlderButton();
});
el('showThinkingCheck').addEventListener('change', (e) => {
  prefs.showThinking = e.target.checked;
  savePrefs(prefs);
  if (state.messages.length) renderAllMessages();
});
el('lightThemeCheck').addEventListener('change', (e) => {
  prefs.theme = e.target.checked ? 'light' : 'dark';
  savePrefs(prefs);
  applyTheme();
});

el('logoutBtn').addEventListener('click', async () => {
  try {
    await api('/api/auth/logout', { method: 'POST' });
  } catch {}
  el('settingsSheet').hidden = true;
  showAuth();
});

document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible' && state.authed && state.currentConvId) {
    fetchNewTailMessages(state.currentConvId);
  }
});

boot();
