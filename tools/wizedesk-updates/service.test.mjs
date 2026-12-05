import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import test from "node:test";
import service from "./service.mjs";

const invite = "known-test-invite-0000000000000000000000000";
const env = {
  WIZEDESK_GITHUB_TOKEN: "fake-github-token",
  WIZEDESK_INVITES: JSON.stringify([createHash("sha256").update(invite).digest("hex")]),
};

function request(path, token = invite) {
  return service.fetch(new Request("https://updates.example.com" + path, {
    headers: token ? { Authorization: "Bearer " + token } : {},
  }), env);
}

test("missing or unknown invitations cannot reach GitHub", async (t) => {
  const fetch = t.mock.method(globalThis, "fetch", () => {
    throw new Error("unauthorized access reached GitHub");
  });
  assert.equal((await request("/manifest", "")).status, 401);
  assert.equal((await request("/download/0.5.3", "unknown-invite-0000000000000000000000")).status, 401);
  assert.equal(fetch.mock.callCount(), 0);
});

test("authorized download streams the asset without forwarding the GitHub credential", async (t) => {
  t.mock.method(globalThis, "fetch", async (url, options) => {
    switch (new URL(url).hostname) {
      case "api.github.com":
        assert.equal(options.headers.Authorization, "Bearer fake-github-token");
        if (url.endsWith("/releases/latest")) {
          return Response.json({
            tag_name: "wizedesk-v0.5.3",
            assets: [
              { id: 1, name: "WizeDesk-v0.5.3.exe" },
              { id: 2, name: "wizedesk-update.json" },
              { id: 3, name: "WizeDesk.exe" },
            ],
          });
        }
        if (url.endsWith("/2")) return Response.json({ manifest: "test", signature: "test" });
        assert(url.endsWith("/1"), "select the versioned executable when both names exist");
        return new Response(null, { status: 302, headers: { Location: "https://release-assets.githubusercontent.com/fixture" } });
      case "release-assets.githubusercontent.com":
        assert.equal(options.headers, undefined);
        return new Response("payload");
      default:
        throw new Error("unexpected asset host");
    }
  });
  assert.equal((await request("/download/0.5.2")).status, 409);
  const manifest = await request("/manifest");
  assert.equal(manifest.status, 200);
  assert.deepEqual(await manifest.json(), { manifest: "test", signature: "test" });
  const response = await request("/download/0.5.3");
  assert.equal(response.status, 200);
  assert.equal(response.headers.get("Cache-Control"), "private, no-store");
  assert.equal(await response.text(), "payload");
});
