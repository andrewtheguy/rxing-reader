// Turns a fixture into the RGBA pixels a canvas would give, for the suite that
// has no browser to decode it. It reads the one kind of PNG that the fixtures
// under `fast_qr/` are: 8-bit greyscale without interlacing.

import { inflateSync } from 'node:zlib';

export interface Pixels {
  data: Uint8Array;
  width: number;
  height: number;
}

export function readGreyscalePng(file: Uint8Array): Pixels {
  const view = new DataView(file.buffer, file.byteOffset, file.byteLength);
  let width = 0;
  let height = 0;
  const compressed: Uint8Array[] = [];
  // after the signature of eight bytes, chunks: length, type, body, checksum
  for (let offset = 8; offset < file.length; ) {
    const length = view.getUint32(offset);
    const type = String.fromCharCode(...file.subarray(offset + 4, offset + 8));
    const body = file.subarray(offset + 8, offset + 8 + length);
    if (type === 'IHDR') {
      width = view.getUint32(offset + 8);
      height = view.getUint32(offset + 12);
      const [depth, colour, , , interlace] = body.subarray(8);
      if (depth !== 8 || colour !== 0 || interlace !== 0) {
        throw new Error('not an 8-bit greyscale PNG without interlacing');
      }
    } else if (type === 'IDAT') {
      compressed.push(body);
    }
    offset += length + 12;
  }

  // each row is the number of its filter, then a byte a pixel: what is left
  // of the pixel after a prediction from its neighbours is taken away
  const rows = inflateSync(Buffer.concat(compressed));
  const grey = new Uint8Array(width * height);
  for (let y = 0; y < height; y++) {
    const filter = rows[y * (width + 1)];
    for (let x = 0; x < width; x++) {
      const at = y * width + x;
      const left = x > 0 ? grey[at - 1] : 0;
      const up = y > 0 ? grey[at - width] : 0;
      const upLeft = x > 0 && y > 0 ? grey[at - width - 1] : 0;
      const predicted = [
        0,
        left,
        up,
        (left + up) >> 1,
        paeth(left, up, upLeft),
      ][filter];
      grey[at] = rows[y * (width + 1) + 1 + x] + predicted;
    }
  }

  const data = new Uint8Array(grey.length * 4).fill(255);
  grey.forEach((value, at) => data.fill(value, at * 4, at * 4 + 3));
  return { data, width, height };
}

/** The neighbour nearest to `left + up - upLeft`. */
function paeth(left: number, up: number, upLeft: number): number {
  const estimate = left + up - upLeft;
  const [toLeft, toUp, toUpLeft] = [left, up, upLeft].map((neighbour) =>
    Math.abs(estimate - neighbour),
  );
  if (toLeft <= toUp && toLeft <= toUpLeft) return left;
  return toUp <= toUpLeft ? up : upLeft;
}
