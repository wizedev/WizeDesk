import { createServer } from "node:http";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import service from "./service.mjs";

const server = createServer(async (incoming, outgoing) => {
  try {
    const request = new Request(new URL(incoming.url, "http://updates.local"), {
      method: incoming.method,
      headers: incoming.headers,
    });
    const response = await service.fetch(request, process.env);
    outgoing.writeHead(response.status, Object.fromEntries(response.headers));
    if (response.body) {
      await pipeline(Readable.fromWeb(response.body), outgoing);
    } else {
      outgoing.end();
    }
  } catch {
    if (!outgoing.headersSent) outgoing.writeHead(502, { "Cache-Control": "private, no-store" });
    outgoing.end();
  }
});
server.listen(Number(process.env.PORT || 8080), "0.0.0.0");
