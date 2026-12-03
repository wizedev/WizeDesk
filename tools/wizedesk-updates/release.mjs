import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, randomBytes, sign } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

const [command, versionOrUrl, executable] = process.argv.slice(2);
const dir = resolve(".wizedesk-release");
const keyFile = resolve(dir, "ed25519-private.pem");
const publicFile = resolve(dir, "ed25519-public.hex");
mkdirSync(dir, { recursive: true, mode: 0o700 });

if (command === "init") {
  try {
    readFileSync(keyFile);
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
    const pair = generateKeyPairSync("ed25519");
    writeFileSync(keyFile, pair.privateKey.export({ type: "pkcs8", format: "pem" }), { mode: 0o600, flag: "wx" });
  }
  const key = createPublicKey(createPrivateKey(readFileSync(keyFile))).export({ type: "spki", format: "der" });
  writeFileSync(publicFile, key.subarray(-32).toString("hex") + "\n");
  console.log(publicFile);
} else if (command === "sign" && /^\d+\.\d+\.\d+$/.test(versionOrUrl) && executable) {
  const bytes = readFileSync(executable);
  const manifest = JSON.stringify({
    version: versionOrUrl,
    sha256: createHash("sha256").update(bytes).digest("hex"),
    size: bytes.length,
  });
  const signature = sign(null, Buffer.from(manifest), createPrivateKey(readFileSync(keyFile))).toString("hex");
  const manifestFile = resolve(executable, "..", "wizedesk-update.json");
  writeFileSync(manifestFile, JSON.stringify({ manifest, signature }) + "\n");
  console.log(manifestFile);
} else if (command === "invite" && versionOrUrl) {
  const url = new URL(versionOrUrl);
  if (url.protocol !== "https:" || url.pathname !== "/" || url.username || url.password || url.search || url.hash) {
    throw new Error("Use the HTTPS origin of the update service.");
  }
  const token = randomBytes(32).toString("base64url");
  url.hash = token;
  console.log("Invite for your friend:", url.href);
  console.log("Digest for the WIZEDESK_INVITES server secret:", createHash("sha256").update(token).digest("hex"));
} else {
  console.error("Usage: node tools/wizedesk-updates/release.mjs init | sign <version> <exe> | invite <https-origin>");
  process.exitCode = 1;
}
