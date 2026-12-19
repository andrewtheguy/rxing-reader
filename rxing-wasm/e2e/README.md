# e2e

Drives the built `rxing-wasm` package, the contents of `rxing-wasm/pkg/`, in
headless Chrome and under Node with no browser at all. `npm test` runs the
bindings as a test build; these run what a release ships: the optimized
`.wasm`, the JavaScript `wasm-pack` generates around it, and the `.d.ts`.

## Running

```bash
npm ci             # install dependencies from package-lock.json
npm run build      # required first: both suites load rxing-wasm/pkg/
npm run typecheck  # check all TypeScript without emitting JavaScript
npm run test:e2e   # both suites — no network, a few seconds
```

The browser suite starts the Google Chrome that is installed on the machine.
`CHROME_PATH` points it at another Chrome-family binary; `playwright-core`
ships no browser of its own, which is why it needs one already installed.

The tests are TypeScript that Node runs as it is, by stripping the types, so
they need the Node of CI: 24.

## The two suites

**`browser.test.ts`** reads the fixture images of `rxing-reader/tests/fixtures/`
the way a page does: the browser decodes the image, the page draws it to a
canvas and passes the `data` of its `ImageData`, a `Uint8ClampedArray`, to the
package. It covers a single symbol, several in one image, each option, content
that is not text, the shape of a detailed symbol, and the `Error` thrown for a
buffer or options that are not valid. Two cases repeat the reading in a
dedicated worker, where there is no `document` and the canvas is an
`OffscreenCanvas`, which is where a page that reads camera frames would run it.
A last one reads an image a hundred times with each function and checks that
the wasm memory is no larger afterwards.

**`node.test.ts`** imports the package under Node and hands `initSync` the bytes
of the `.wasm`, since Node cannot `fetch` a file. It is written against the
package's own declarations, so `npm run typecheck` is half of it: the calls
have to typecheck, and the options the bindings turn down have to be type
errors too, which `@ts-expect-error` asserts. Its pixels come from
`support/png.ts`, which reads the one kind of PNG the `fast_qr` fixtures are.

Where an image holds several symbols the tests sort them before comparing: the
order in which symbols are reported is not part of the contract.

## How the harness works

Typed arrays and the wasm instance cannot cross the CDP boundary, so
`harness/index.html` does the reading in the page and exposes methods that
return plain JSON, with the content of each symbol in hexadecimal.
`support/browser.ts` gives the Node side a `call(method, ...args)` that runs
one of them, and `support/server.ts` serves the repository on a loopback port
so the page can import the package and load the fixtures without a bundler.
The harness re-throws what the bindings throw only when it is an `Error`, which
is what lets a test assert on the message.

`harness/worker.js` is the same for the worker: the page forwards a call to it
as a message and gets the symbols back as the `Uint8Array`s they are.
