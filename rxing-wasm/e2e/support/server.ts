// Serves the repository over loopback, so a page can import the built
// `rxing-wasm/pkg/` and load the fixture images without a bundler.

import { createReadStream } from 'node:fs';
import { stat } from 'node:fs/promises';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { extname, join, posix, resolve, sep } from 'node:path';

export const REPO_ROOT = resolve(import.meta.dirname, '..', '..', '..');
const HARNESS = join(REPO_ROOT, 'rxing-wasm', 'e2e', 'harness', 'index.html');

// `.wasm` has to be `application/wasm`: the package compiles the module while
// it downloads, and the browser refuses to under any other type.
const MIME: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
};

/** Start the server on a random loopback port. */
export async function startServer(): Promise<{
  origin: string;
  close(): Promise<void>;
}> {
  const server = createServer(async (request, response) => {
    // the path of a URL, which has forward slashes on every system: `join`
    // below is what turns it into a path of this one
    const path = posix.normalize(
      decodeURIComponent(
        new URL(request.url ?? '/', 'http://localhost').pathname,
      ),
    );
    // The browser asks for a favicon on its own; a 404 for it is the only
    // noise in an otherwise readable console log.
    if (path === '/favicon.ico') {
      response.writeHead(204).end();
      return;
    }
    const file = path === '/' ? HARNESS : join(REPO_ROOT, path);
    if (!file.startsWith(REPO_ROOT + sep)) {
      response.writeHead(403).end();
      return;
    }
    try {
      const info = await stat(file);
      if (!info.isFile()) throw new Error('not a file');
      response.writeHead(200, {
        'content-type': MIME[extname(file)] ?? 'application/octet-stream',
        'content-length': info.size,
      });
      createReadStream(file).pipe(response);
    } catch {
      response.writeHead(404).end();
    }
  });

  await new Promise<void>((ready) => server.listen(0, '127.0.0.1', ready));
  const address = server.address() as AddressInfo;
  return {
    origin: `http://127.0.0.1:${address.port}`,
    async close() {
      await new Promise<void>((closed) => server.close(() => closed()));
    },
  };
}
