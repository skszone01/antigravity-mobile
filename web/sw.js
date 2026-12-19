// Lightweight App-Shell Service Worker.
// Caches ONLY static shell assets; NEVER caches private /api/* responses.
const CACHE_NAME = 'ag-mobile-shell-v1';
const SHELL_ASSETS = [
  '/',
  '/styles.css',
  '/app.js',
  '/viewer.js',
  '/markdown.js',
  '/manifest.webmanifest',
  '/icon.svg',
  '/icon-192.png',
  '/apple-touch-icon.png',
];

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then((cache) => cache.addAll(SHELL_ASSETS)).then(() => self.skipWaiting())
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE_NAME).map((k) => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;
  // Never intercept API or SSE streams
  if (url.pathname.startsWith('/api/')) return;

  // Network-first for shell so updates land cleanly while still working briefly offline
  event.respondWith(
    fetch(req)
      .then((resp) => {
        if (resp.ok && SHELL_ASSETS.includes(url.pathname)) {
          const clone = resp.clone();
          caches.open(CACHE_NAME).then((cache) => cache.put(req, clone));
        }
        return resp;
      })
      .catch(() => caches.match(req))
  );
});
