// Service worker: shows Matinee's notifications and handles their buttons
// (approve / deny a request straight from the notification).

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

self.addEventListener("push", (event) => {
  let data = {};
  try { data = event.data ? event.data.json() : {}; } catch (_) { data = { title: "Matinee", body: event.data && event.data.text() }; }
  const actions = (data.actions || []).slice(0, 2).map((a, i) => ({ action: "a" + i, title: a.title }));
  event.waitUntil(self.registration.showNotification(data.title || "Matinee", {
    body: data.body || "",
    icon: "/icon.svg",
    badge: "/icon.svg",
    image: data.image || undefined,
    tag: data.tag || data.url || "matinee",
    renotify: true,
    requireInteraction: actions.length > 0,
    actions,
    data,
  }));
});

self.addEventListener("notificationclick", (event) => {
  const data = event.notification.data || {};
  event.notification.close();
  const index = event.action ? Number(event.action.slice(1)) : -1;
  const action = (data.actions || [])[index];
  if (action) {
    event.waitUntil(
      fetch(action.url, { method: "POST" })
        .then(async (r) => {
          const text = r.ok ? await r.json().catch(() => "Done") : "Couldn't do that";
          return self.registration.showNotification(r.ok ? String(text) : "Couldn't do that", {
            body: r.ok ? "" : "Open Matinee to try again.",
            icon: "/icon.svg",
            tag: "matinee-result",
          });
        })
        .catch(() => self.clients.openWindow(data.url || "/"))
    );
    return;
  }
  event.waitUntil(self.clients.openWindow(data.url || "/"));
});
