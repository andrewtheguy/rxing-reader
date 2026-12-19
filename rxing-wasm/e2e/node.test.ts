// The built package under Node, with no browser: imported as the module it
// is, typed by its own `.d.ts`, and given the bytes of the `.wasm`, since Node
// has no `fetch` for a file. `npm run typecheck` checks the calls below
// against the declarations, so this file is also the test of those.
//
//   npm run test:e2e
//
// Needs a build (`npm run build`).

import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { before, describe, it } from 'node:test';
import {
  initSync,
  read_qr_codes_rgba,
  read_qr_codes_rgba_detailed,
  type DetailedQrSymbol,
  type ReadOptions,
} from '../pkg/rxing_wasm.js';
import { readGreyscalePng, type Pixels } from './support/png.ts';
import { REPO_ROOT } from './support/server.ts';

const WASM = join(REPO_ROOT, 'rxing-wasm', 'pkg', 'rxing_wasm_bg.wasm');
const FIXTURES = join(REPO_ROOT, 'rxing-reader', 'tests', 'fixtures');

describe('rxing-wasm under Node', () => {
  /** A version 1 symbol holding the digits 0 to 7. */
  let image: Pixels;

  before(async () => {
    initSync({ module: await readFile(WASM) });
    image = readGreyscalePng(
      await readFile(join(FIXTURES, 'fast_qr', 'numeric_l_v01_mask0.png')),
    );
  });

  it('reads a symbol from RGBA pixels', () => {
    const { data, width, height } = image;
    const symbols: Uint8Array[] = read_qr_codes_rgba(data, width, height);
    assert.equal(symbols.length, 1);
    assert.ok(symbols[0] instanceof Uint8Array);
    assert.equal(new TextDecoder().decode(symbols[0]), '01234567');
  });

  it('takes the data of an ImageData, which is a Uint8ClampedArray', () => {
    const { width, height } = image;
    const data = new Uint8ClampedArray(image.data);
    assert.equal(read_qr_codes_rgba(data, width, height).length, 1);
    assert.equal(read_qr_codes_rgba_detailed(data, width, height).length, 1);
  });

  it('takes the options its types declare', () => {
    const { data, width, height } = image;
    const options: ReadOptions = {
      try_harder: true,
      try_invert: true,
      binarizer: 'global_histogram',
      binarizer_fallback: true,
      max_symbols: 1,
    };
    for (const given of [options, {}, null, undefined]) {
      const symbols = read_qr_codes_rgba(data, width, height, given);
      assert.equal(symbols.length, 1);
    }
  });

  it('describes a symbol as its types declare', () => {
    const { data, width, height } = image;
    const symbols: DetailedQrSymbol[] = read_qr_codes_rgba_detailed(
      data,
      width,
      height,
    );
    assert.equal(symbols.length, 1);
    const { bytes, ...described } = symbols[0];
    assert.deepEqual(described, {
      version: 1,
      error_correction_level: 'L',
      mask: 0,
      modes: ['Numeric'],
      ecis: ['3'],
      symbology: { code: 'Q', modifier: '1', ai_flag: 'None' },
    });
    assert.ok(bytes instanceof Uint8Array);
    assert.equal(new TextDecoder().decode(bytes), '01234567');
  });

  it('throws an Error for what its types turn down', () => {
    const { data, width, height } = image;
    assert.throws(
      // @ts-expect-error the option is try_harder
      () => read_qr_codes_rgba(data, width, height, { tryHarder: true }),
      { name: 'Error', message: 'unknown option "tryHarder"' },
    );
    assert.throws(
      // @ts-expect-error there is no such binarizer
      () => read_qr_codes_rgba_detailed(data, width, height, { binarizer: 'otsu' }),
      {
        name: 'Error',
        message: 'binarizer must be "hybrid" or "global_histogram", not "otsu"',
      },
    );
  });

  it('throws an Error for a buffer that does not match the dimensions', () => {
    const { data, width, height } = image;
    assert.throws(() => read_qr_codes_rgba(data.subarray(1), width, height), {
      name: 'Error',
      message: `pixel buffer holds ${data.length - 1} bytes, but the dimensions call for ${data.length}`,
    });
  });
});
