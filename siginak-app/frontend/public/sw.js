const CACHE_NAME = 'siginak-portal-v3';
const PRECACHE_URLS = [
  '/',
  '/index.html',
  '/manifest.webmanifest',
  '/icon.svg',
  '/pdf.worker.min.mjs',
  '/wasm/zxing_reader.wasm',
];

self.addEventListener('install', (e) => {
  e.waitUntil(
    caches
      .open(CACHE_NAME)
      .then((cache) => cache.addAll(PRECACHE_URLS).catch(() => {}))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (e) => {
  e.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(keys.filter((k) => k !== CACHE_NAME).map((k) => caches.delete(k))),
      )
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (e) => {
  const req = e.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;
  // Never intercept dynamic APIs, map streams, Kiwix articles, or range-streamed media
  if (
    url.pathname.startsWith('/api/') ||
    url.pathname.startsWith('/harita/') ||
    url.pathname.startsWith('/kiwix/') ||
    url.pathname.startsWith('/media/') ||
    url.pathname.startsWith('/local-site/') ||
    url.pathname.startsWith('/cyberchef/') ||
    url.pathname === '/cyberchef' ||
    url.pathname.startsWith('/it-tools/') ||
    url.pathname === '/it-tools' ||
    req.headers.has('range')
  ) {
    return;
  }
  e.respondWith(
    fetch(req)
      .then((res) => {
        if (res && res.status === 200 && res.type === 'basic') {
          const clone = res.clone();
          caches.open(CACHE_NAME).then((cache) => cache.put(req, clone)).catch(() => {});
        }
        return res;
      })
      .catch(() => caches.match(req).then((cached) => cached || caches.match('/'))),
  );
});

