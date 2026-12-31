const API_URL = "http://127.0.0.1:47621/api/capture";

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: "bynox-download-link",
    title: "Download with Bynox",
    contexts: ["link", "video", "audio", "image"]
  });
  chrome.storage.sync.get(["captureEnabled", "minBytes", "excludedHosts"], (res) => {
    if (res.captureEnabled === undefined) {
      chrome.storage.sync.set({ captureEnabled: true, minBytes: 1024 * 1024, excludedHosts: [] });
    }
  });
});

async function sendToBynox(url, referer = "") {
  try {
    let cookiesHeader = "";
    try {
      const cookies = await chrome.cookies.getAll({ url });
      cookiesHeader = cookies.map(c => `${c.name}=${c.value}`).join("; ");
    } catch (_) {}

    const resp = await fetch(API_URL, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        url,
        referer,
        cookies: cookiesHeader,
        userAgent: navigator.userAgent
      })
    });
    return resp.ok;
  } catch (_) {
    return false;
  }
}

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId !== "bynox-download-link") return;
  const target = info.linkUrl || info.srcUrl;
  if (target) {
    await sendToBynox(target, tab?.url || "");
  }
});

chrome.downloads.onCreated.addListener(async (item) => {
  const cfg = await chrome.storage.sync.get(["captureEnabled", "minBytes", "excludedHosts"]);
  if (!cfg.captureEnabled) return;
  const url = item.finalUrl || item.url || "";
  if (!url.startsWith("http://") && !url.startsWith("https://")) return;

  const minBytes = Number(cfg.minBytes || 0);
  if (item.fileSize > 0 && item.fileSize < minBytes) return;

  try {
    const host = new URL(url).hostname.toLowerCase();
    const excluded = Array.isArray(cfg.excludedHosts) ? cfg.excludedHosts : [];
    if (excluded.some(h => host === h || host.endsWith("." + h))) return;
  } catch (_) {}

  const sent = await sendToBynox(url, item.referrer || "");
  if (sent) {
    chrome.downloads.cancel(item.id, () => {
      chrome.downloads.erase({ id: item.id });
    });
  }
});
