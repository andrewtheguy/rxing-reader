// The worker half of the harness: the package in a dedicated worker, where
// there is no `window` and no `document`, which is where a page that reads
// camera frames would run it. What the page asks arrives as messages and what
// is answered goes back the same way, so the Node side drives it through the
// page like everything else.
import init, { read_qr_codes_rgba } from '/rxing-wasm/pkg/rxing_wasm.js';

const FIXTURES = '/rxing-reader/tests/fixtures';

const handlers = {
  /** Read a fixture from the `ImageData` of an `OffscreenCanvas`. */
  async read({ fixture, options }) {
    const response = await fetch(`${FIXTURES}/${fixture}`);
    if (!response.ok) {
      throw new Error(`${fixture} answered HTTP ${response.status}`);
    }
    const bitmap = await createImageBitmap(await response.blob());
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    const context = canvas.getContext('2d', { willReadFrequently: true });
    context.drawImage(bitmap, 0, 0);
    bitmap.close();
    const { data, width, height } = context.getImageData(0, 0, canvas.width, canvas.height);
    // the `Uint8Array`s are posted as they are: a structured clone carries them
    return { width, height, symbols: read_qr_codes_rgba(data, width, height, options) };
  },
};

await init();

onmessage = async ({ data: { id, method, args } }) => {
  try {
    const handler = handlers[method];
    if (!handler) throw new Error(`Worker has no method "${method}"`);
    postMessage({ id, result: await handler(args) });
  } catch (error) {
    // as in the page: what is no `Error` goes back without its text, so that
    // a test cannot take it for the message of one
    const message =
      error instanceof Error ? error.message : `thrown, and not an Error: a ${typeof error}`;
    postMessage({ id, error: message });
  }
};

postMessage({ type: 'ready' });
