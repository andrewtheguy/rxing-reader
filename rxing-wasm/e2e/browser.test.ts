// The built package in headless Chrome: fixture images decoded by the browser,
// drawn to a canvas and read from its `ImageData`, in a page and in a worker.
//
//   npm run test:e2e
//
// Needs a build (`npm run build`) and Google Chrome, or a Chrome-family binary
// named by CHROME_PATH.

import assert from 'node:assert/strict';
import { after, before, describe, it } from 'node:test';
import { openHarness, type BrowserHarness } from './support/browser.ts';

/** The content of `qr_sample.png`, and of a symbol where there are several. */
const SAMPLE = hex('jfghjghjghfkghjkghj');
/** The content of the other symbol of `qr_two_codes.png`. */
const STYLING = hex('https://qr-code-styling.com');
// The order in which symbols are reported is not part of the contract, so
// where there are several they are sorted before they are compared. STYLING
// sorts before SAMPLE.

function hex(text: string): string {
  return Buffer.from(text).toString('hex');
}

describe('rxing-wasm in a browser', () => {
  let harness: BrowserHarness;

  before(async () => {
    harness = await openHarness();
  });

  after(async () => {
    await harness?.close();
  });

  describe('read_qr_codes_rgba', () => {
    it('reads the ImageData of a canvas', async () => {
      assert.deepEqual(await harness.call('read', 'qr_sample.png'), {
        width: 297,
        height: 297,
        symbols: [SAMPLE],
      });
    });

    it('reads every symbol of an image', async () => {
      const two = await harness.call('read', 'qr_two_codes.png');
      assert.deepEqual(two.symbols.sort(), [STYLING, SAMPLE]);
      const three = await harness.call('read', 'qr_three_codes.png');
      assert.deepEqual(three.symbols.sort(), [STYLING, SAMPLE, SAMPLE]);
    });

    it('stops at max_symbols', async () => {
      const one = await harness.call('read', 'qr_three_codes.png', {
        max_symbols: 1,
      });
      assert.equal(one.symbols.length, 1);
      assert.ok([SAMPLE, STYLING].includes(one.symbols[0]));
      const two = await harness.call('read', 'qr_three_codes.png', {
        max_symbols: 2,
      });
      assert.equal(two.symbols.length, 2);
      const all = await harness.call('read', 'qr_three_codes.png', {
        max_symbols: 9,
      });
      assert.equal(all.symbols.length, 3);
    });

    it('reads a light symbol on dark only with try_invert', async () => {
      const fixture = 'qr_sample_inverted.png';
      assert.deepEqual((await harness.call('read', fixture)).symbols, []);
      const inverted = await harness.call('read', fixture, { try_invert: true });
      assert.deepEqual(inverted.symbols, [SAMPLE]);
    });

    it('takes every option at once, and null for none', async () => {
      for (const binarizer of ['hybrid', 'global_histogram']) {
        const read = await harness.call('read', 'qr_sample.png', {
          try_harder: true,
          try_invert: true,
          binarizer,
          binarizer_fallback: true,
          max_symbols: 1,
        });
        assert.deepEqual(read.symbols, [SAMPLE], binarizer);
      }
      const none = await harness.call('read', 'qr_sample.png', null);
      assert.deepEqual(none.symbols, [SAMPLE]);
    });

    it('gives an empty array for an image without a symbol', async () => {
      assert.deepEqual(await harness.call('readZeros', 64 * 64 * 4, 64, 64), []);
      assert.deepEqual(await harness.call('readZeros', 0, 0, 0), []);
    });

    it('keeps content that is not text byte for byte', async () => {
      // "byte/q/v03/" and then 0x00 and 0xff
      const read = await harness.call('read', 'fast_qr/byte_q_v03_mask2.png');
      assert.deepEqual(read.symbols, ['627974652f712f7630332f00ff']);
    });
  });

  describe('read_qr_codes_rgba_detailed', () => {
    it('describes a symbol as documented', async () => {
      const symbols = await harness.call(
        'readDetailed',
        'fast_qr/numeric_l_v01_mask0.png',
      );
      assert.deepEqual(symbols, [
        {
          version: 1,
          error_correction_level: 'L',
          mask: 0,
          modes: ['Numeric'],
          ecis: ['3'],
          symbology: { code: 'Q', modifier: '1', ai_flag: 'None' },
          bytes: hex('01234567'),
          bytesType: 'Uint8Array',
        },
      ]);
    });

    it('describes every symbol of an image', async () => {
      const symbols = await harness.call('readDetailed', 'qr_two_codes.png');
      assert.deepEqual(
        symbols
          .map(({ version, error_correction_level, mask, bytes }) => ({
            version,
            error_correction_level,
            mask,
            bytes,
          }))
          .sort((one, other) => one.version - other.version),
        [
          { version: 2, error_correction_level: 'M', mask: 6, bytes: SAMPLE },
          { version: 3, error_correction_level: 'Q', mask: 4, bytes: STYLING },
        ],
      );
    });
  });

  describe('what cannot be read', () => {
    it('throws an Error for a buffer that does not match the dimensions', async () => {
      await assert.rejects(
        () => harness.call('readZeros', 15, 2, 2),
        /pixel buffer holds 15 bytes, but the dimensions call for 16/,
      );
    });

    it('throws an Error for options that are not valid', async () => {
      const turnedDown: [options: Record<string, unknown>, message: RegExp][] = [
        [{ tryHarder: true }, /unknown option "tryHarder"/],
        [{ try_harder: 1 }, /try_harder must be a boolean/],
        [
          { binarizer: 'otsu' },
          /binarizer must be "hybrid" or "global_histogram", not "otsu"/,
        ],
        [{ max_symbols: 0 }, /max_symbols must be a positive integer/],
      ];
      for (const [options, message] of turnedDown) {
        await assert.rejects(
          () => harness.call('read', 'qr_sample.png', options),
          message,
        );
        await assert.rejects(
          () => harness.call('readDetailed', 'qr_sample.png', options),
          message,
        );
      }
    });
  });

  describe('in a dedicated worker', () => {
    it('reads the ImageData of an OffscreenCanvas', async () => {
      assert.deepEqual(await harness.call('workerRead', 'qr_sample.png'), {
        width: 297,
        height: 297,
        symbols: [SAMPLE],
      });
      const two = await harness.call('workerRead', 'qr_two_codes.png', {
        try_harder: true,
      });
      assert.deepEqual(two.symbols.sort(), [STYLING, SAMPLE]);
    });

    it('throws there as it does in a page', async () => {
      await assert.rejects(
        () => harness.call('workerRead', 'qr_sample.png', { tryHarder: true }),
        /unknown option "tryHarder"/,
      );
    });
  });

  it('does not grow its memory from one read to the next', async () => {
    // every frame of a camera is a read, so a leak of any size would add up
    const { before, after } = await harness.call(
      'memoryAcrossReads',
      'qr_two_codes.png',
      100,
    );
    assert.equal(after, before);
  });
});
