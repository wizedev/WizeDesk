const REPO = "https://api.github.com/repos/wizedev/WizeDesk";

async function authorized(request, env) {
  const token = request.headers.get("Authorization")?.match(/^Bearer ([\w-]{32,128})$/)?.[1];
  if (!token) return false;
  const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(token));
  const digest = [...new Uint8Array(hash)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
  const invites = JSON.parse(env.WIZEDESK_INVITES || "[]");
  return Array.isArray(invites) && invites.includes(digest);
}

function github(url, env, accept = "application/vnd.github+json") {
  return fetch(url, {
    redirect: "manual",
    headers: {
      Accept: accept,
      Authorization: "Bearer " + env.WIZEDESK_GITHUB_TOKEN,
      "User-Agent": "WizeDesk-Updates",
    },
  });
}

async function assetResponse(id, env) {
  if (!Number.isSafeInteger(id) || id <= 0) return null;
  const asset = await github(REPO + "/releases/assets/" + id, env, "application/octet-stream");
  if (asset.ok) return asset;
  if (asset.status !== 302 || !asset.headers.has("Location")) return null;

  const target = new URL(asset.headers.get("Location"));
  if (target.protocol !== "https:" || !target.hostname.endsWith(".githubusercontent.com")) {
    return null;
  }
  const download = await fetch(target, { redirect: "error" });
  return download.ok ? download : null;
}

function reply(body, status = 200, contentType = "text/plain") {
  return new Response(body, {
    status,
    headers: { "Cache-Control": "private, no-store", "Content-Type": contentType },
  });
}

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    const version = path.match(/^\/download\/(\d+\.\d+\.\d+)$/)?.[1];
    if (request.method !== "GET" || (path !== "/manifest" && !version)) {
      return reply("Not found", 404);
    }

    try {
      if (!await authorized(request, env)) return reply("Invalid invite", 401);
      if (!env.WIZEDESK_GITHUB_TOKEN) return reply("Updates unavailable", 503);

      const release = await github(REPO + "/releases/latest", env);
      if (!release.ok) return reply("Updates unavailable", 502);
      const data = await release.json();
      if (version && !["wizedesk-v" + version, "v" + version].includes(data.tag_name)) {
        return reply("Release changed", 409);
      }

      const entry = version
        ? data.assets?.find((asset) => asset.name === "WizeDesk-v" + version + ".exe")
          ?? data.assets?.find((asset) => asset.name === "WizeDesk.exe")
        : data.assets?.find((asset) => asset.name === "wizedesk-update.json");
      if (!entry) return reply("File unavailable", 404);

      const asset = await assetResponse(entry.id, env);
      if (!asset) return reply("Download unavailable", 502);
      return reply(asset.body, 200, version ? "application/octet-stream" : "application/json");
    } catch {
      return reply("Updates unavailable", 502);
    }
  },
};
