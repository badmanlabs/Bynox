chrome.storage.sync.get(["captureEnabled", "minBytes", "excludedHosts"], (cfg) => {
  document.getElementById("enabled").checked = cfg.captureEnabled !== false;
  document.getElementById("minKb").value = Math.round((cfg.minBytes ?? 1024 * 1024) / 1024);
  document.getElementById("excluded").value = (cfg.excludedHosts || []).join("\n");
});

document.getElementById("save").onclick = () => {
  const captureEnabled = document.getElementById("enabled").checked;
  const minBytes = Math.max(0, Number(document.getElementById("minKb").value)) * 1024;
  const excludedHosts = document.getElementById("excluded").value
    .split("\n")
    .map(s => s.trim().toLowerCase())
    .filter(Boolean);
  chrome.storage.sync.set({ captureEnabled, minBytes, excludedHosts }, () => {
    document.getElementById("status").textContent = "Saved!";
    setTimeout(() => document.getElementById("status").textContent = "Endpoint: 127.0.0.1:47621", 1500);
  });
};
