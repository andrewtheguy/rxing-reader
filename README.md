# rxing-reader

Standalone Rust workspace providing a trimmed, QR-reading-only fork of
[`rxing`](https://crates.io/crates/rxing) v0.9.0 together with a thin
`wasm-bindgen` wrapper.

## Crates

- `rxing-reader`: the trimmed decoder library. Other formats and the
  encoder paths from upstream `rxing` have been removed.
- `rxing-wasm`: `wasm-bindgen` wrapper around `rxing-reader`. Distributed
  as a `.tgz` attached to each [GitHub release](https://github.com/andrewtheguy/rxing-reader/releases)
  (not published to the npm registry).
- `rxing-cli`: command-line wrapper around `rxing-reader`. Decodes QR
  codes from a local image file or an http(s) URL. Prebuilt binaries
  for `linux-amd64`, `linux-arm64`, `macos-arm64`, and `windows-amd64`
  are attached to each [GitHub release](https://github.com/andrewtheguy/rxing-reader/releases).

## Using `rxing-reader` from Rust

`Cargo.toml`:

```toml
[dependencies]
rxing-reader = { git = "https://github.com/andrewtheguy/rxing-reader" }
image = "0.25"
```

`src/main.rs`:

```rust
use image::ImageReader;
use rxing_reader::{DecodeOptions, LumaImage, decode};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let img = ImageReader::open("qr.png")?.decode()?.to_rgba8();
    let (width, height) = (usize::try_from(img.width())?, usize::try_from(img.height())?);
    // One byte a pixel; `LumaImage::new` takes pixels that are greyscale already.
    let image = LumaImage::from_rgba(img.as_raw(), width, height)?;

    let options = DecodeOptions::default().try_harder(true);
    for symbol in decode(&image, &options) {
        println!(
            "version {} at level {}: {}",
            symbol.version,
            symbol.error_correction_level,
            String::from_utf8_lossy(&symbol.bytes),
        );
    }
    Ok(())
}
```

`decode` cannot fail: an image without a readable symbol gives an empty
vector. `DecodeOptions::default()` is one fast pass that reports every
symbol; its setters switch on the retries:

| Setter | Default | |
|---|---|---|
| `try_harder(bool)` | `false` | Scan more densely and, when nothing is found, retry after closing small gaps in the dark areas and at reduced resolutions. |
| `try_invert(bool)` | `false` | When nothing is found, retry with black and white swapped. |
| `binarizer(Binarizer)` | `Binarizer::Hybrid` | `Hybrid` follows the local brightness; `GlobalHistogram` is faster and fails on unevenly lit images. |
| `binarizer_fallback(bool)` | `false` | When nothing is found, retry everything with the other binarizer. |
| `max_symbols(Option<NonZeroUsize>)` | `None` | Stop after this many symbols. |

Symbols are found at any rotation and when mirrored. Each `QrSymbol`
carries the content as bytes together with the version, error correction
level, mask, modes, ECI designations, symbology identifier and, for a
symbol of a set, its structured-append position. The crate does not
convert text between character sets: the bytes are as encoded, also
where the symbology modifier is `2`, `4` or `6`, which here only says
that the symbol designates character sets.

## Using `@andrewtheguy/rxing-wasm` from JavaScript

The wasm package is not on the npm registry. Install it from the `.tgz`
asset attached to a [GitHub release](https://github.com/andrewtheguy/rxing-reader/releases).
Pick a release tag, copy the asset URL, and install directly from it:

```sh
npm install https://github.com/andrewtheguy/rxing-reader/releases/download/v0.0.15/andrewtheguy-rxing-wasm-0.0.15.tgz
```

Or pin it in `package.json` so `npm ci` is reproducible:

```json
{
  "dependencies": {
    "@andrewtheguy/rxing-wasm": "https://github.com/andrewtheguy/rxing-reader/releases/download/v0.0.15/andrewtheguy-rxing-wasm-0.0.15.tgz"
  }
}
```

The tarball is the exact `wasm-pack` output (the contents of
`rxing-wasm/pkg/`); npm unpacks it under the scoped package name from
its internal `package.json`, so imports keep using `@andrewtheguy/rxing-wasm`:

```js
import init, { read_qr_codes_rgba } from "@andrewtheguy/rxing-wasm";

await init();
const { data, width, height } = ctx.getImageData(0, 0, canvas.width, canvas.height);
const symbols = read_qr_codes_rgba(data, width, height, {
    try_harder: true,
    binarizer_fallback: true,
});
for (const bytes of symbols) {
    console.log(new TextDecoder().decode(bytes));
}
```

The fourth argument is optional, and so is each of its properties:

| Option | Type | Default |
|---|---|---|
| `try_harder` | `boolean` | `false` |
| `try_invert` | `boolean` | `false` |
| `binarizer` | `"hybrid" \| "global_histogram"` | `"hybrid"` |
| `binarizer_fallback` | `boolean` | `false` |
| `max_symbols` | positive integer | no limit |

They mean what the setters of the same names mean in Rust. An unknown
option, a value of the wrong type, or a pixel buffer whose length is not
`width * height * 4` throws an `Error`; an image without a readable
symbol returns an empty array.

`read_qr_codes_rgba_detailed` takes the same arguments and returns an
object for each symbol: `version`, `error_correction_level`, `mask`,
`modes`, `ecis`, `symbology`, `bytes` and, for a symbol of a set,
`structured_append`. The package's `.d.ts` declares both shapes as
`ReadOptions` and `DetailedQrSymbol`.

## Using `rxing-cli`

Download a prebuilt tarball from a [GitHub release](https://github.com/andrewtheguy/rxing-reader/releases)
and extract the `rxing-cli` binary:

```sh
curl -L https://github.com/andrewtheguy/rxing-reader/releases/download/v0.0.15/rxing-cli-v0.0.15-linux-amd64.tar.gz \
  | tar -xz
./rxing-cli --help
```

Or build from source:

```sh
cargo install --git https://github.com/andrewtheguy/rxing-reader rxing-cli
```

The CLI accepts a local file path or an http(s) URL and supports two
output formats:

```sh
# Plain text (default). Caps decode at 1 result; invalid UTF-8 bytes are
# mapped to Latin-1 code points (byte = char). Exits 1 when no QR is found
# (JSON prints `[]` and exits 0); any error exits 2.
rxing-cli qr.png
# jfghjghjghfkghjkghj

# JSON. Returns every detection as an array; each entry carries the QR
# metadata (version, EC level, mask, modes, ECIs, symbology, and
# `structured_append` when present) plus the payload as a `text` field.
# Non-ASCII code points are escaped as `\uXXXX` so the wire bytes are pure
# ASCII (matches Python `json.dumps(ensure_ascii=True)`).
rxing-cli --format json https://example.com/qr.png
# [{"version":3,"error_correction_level":"Q","mask":4,"modes":["Byte"],"ecis":["unknown"],"symbology":{"code":"Q","modifier":"1","ai_flag":"None"},"text":"https://qr-code-styling.com"},
#  {"version":2,"error_correction_level":"M","mask":6,"modes":["Byte"],"ecis":["unknown"],"symbology":{"code":"Q","modifier":"1","ai_flag":"None"},"text":"jfghjghjghfkghjkghj"}]

# JSON-only: pass --binary to emit every payload as base64 instead of
# text. The choice applies uniformly to every detection in the call, so
# consumers don't have to probe each entry for shape. Combining --binary
# with --format text (or no --format) is rejected with an error.
rxing-cli --format json --binary qr.png
# [{"version":2,"error_correction_level":"M","mask":6,"modes":["Byte"],"ecis":["unknown"],"symbology":{"code":"Q","modifier":"1","ai_flag":"None"},"bytes_b64":"amZnaGpnaGpnaGZrZ2hqa2doag=="}]
```

The decode options are not exposed: the CLI reads one image, so it always
looks as thoroughly as the library can (`try_harder`, `try_invert` and
`binarizer_fallback` switched on).

## Build and test

```sh
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items
cargo test  --workspace --release

cd rxing-wasm
npm install
npm run build
npm test
npm run typecheck
npm run test:e2e
```

`npm run build` invokes the `wasm-pack` version pinned in
`rxing-wasm/package-lock.json` and writes package artifacts to
`rxing-wasm/pkg/`; `npm test` runs the tests of the JavaScript bindings
in Node. Always invoke `wasm-pack` through `npm`/`npx` so the pinned
version is used; do not call a system-wide cargo-installed binary.

`npm run test:e2e` drives the built package in headless Chrome, reading
fixture images from a canvas in a page and in a worker, and under Node
with no browser; `npm run typecheck` checks those tests against the
package's `.d.ts`. Both need the build, and the first needs Google Chrome
installed or `CHROME_PATH` set: see `rxing-wasm/e2e/README.md`.

The library's tests are of four kinds: unit tests beside the code,
property tests (`proptest`), round trips through an independent encoder
(`rxing-reader/tests/roundtrip.rs`), and fixture images whose decoded
results are recorded in `rxing-reader/tests/golden/fixtures.txt`. A
change that is meant to alter those results regenerates the file with
`UPDATE_GOLDEN=1 cargo test --release -p rxing-reader --test golden`.

## License

Apache-2.0. See `LICENSE`.
