// Launches headless Chrome on the harness page and hands tests a `call`
// function that runs one harness method inside it.

import { access } from 'node:fs/promises';
import { constants } from 'node:fs';
import { join } from 'node:path';
import { chromium, type Browser, type Page } from 'playwright-core';
import { REPO_ROOT, startServer } from './server.ts';

const CHROME_PATH = process.env.CHROME_PATH;
const PACKAGE = join(REPO_ROOT, 'rxing-wasm', 'pkg', 'rxing_wasm.js');

/**
 * The options object of a read. Not the package's `ReadOptions`: the cases
 * that expect an error pass what that type turns down.
 */
export type Options = Record<string, unknown> | null;

/** What a read found: the content of each symbol, in hexadecimal. */
export interface Read {
  width: number;
  height: number;
  symbols: string[];
}

/** A `DetailedQrSymbol` as it crosses to the test. */
export interface DetailedSymbol {
  version: number;
  error_correction_level: string;
  mask: number;
  modes: string[];
  structured_append?: { index: number; count: number; parity: number };
  ecis: string[];
  symbology: { code: string; modifier: string; ai_flag: string };
  /** The content, in hexadecimal. */
  bytes: string;
  /** The name of the constructor of `bytes` in the page. */
  bytesType: string;
}

export interface HarnessCalls {
  read: { args: [fixture: string, options?: Options]; result: Read };
  readDetailed: {
    args: [fixture: string, options?: Options];
    result: DetailedSymbol[];
  };
  readZeros: {
    args: [byteLength: number, width: number, height: number, options?: Options];
    result: string[];
  };
  workerRead: { args: [fixture: string, options?: Options]; result: Read };
  memoryAcrossReads: {
    args: [fixture: string, rounds: number];
    result: { before: number; after: number };
  };
}

type HarnessMethod = keyof HarnessCalls;

export interface BrowserHarness {
  call<Method extends HarnessMethod>(
    method: Method,
    ...args: HarnessCalls[Method]['args']
  ): Promise<HarnessCalls[Method]['result']>;
  close(): Promise<void>;
}

declare global {
  var harness: Record<string, (...args: unknown[]) => unknown> | undefined;
}

async function launch(): Promise<Browser> {
  try {
    // without a path, the Google Chrome installed where each system keeps it
    return await chromium.launch(
      CHROME_PATH ? { executablePath: CHROME_PATH } : { channel: 'chrome' },
    );
  } catch (error) {
    throw new Error(
      'Chrome did not start. Set CHROME_PATH to a Chrome-family binary.',
      { cause: error },
    );
  }
}

export async function openHarness(): Promise<BrowserHarness> {
  try {
    await access(PACKAGE, constants.R_OK);
  } catch {
    throw new Error(`${PACKAGE} is missing. Run \`npm run build\` first.`);
  }

  const browser = await launch();
  const server = await startServer();
  let page: Page;
  // a harness that never appears is explained by what the page said
  const said: string[] = [];
  try {
    page = await browser.newPage();
    page.on('console', (message) => said.push(message.text()));
    page.on('pageerror', (error) => said.push(`page error: ${error.message}`));
    await page.goto(`${server.origin}/`);
    await page.waitForFunction(() => Boolean(globalThis.harness));
  } catch (error) {
    // or the test run would wait on them for ever
    await browser.close();
    await server.close();
    throw new Error(`The harness did not load:\n${said.join('\n')}`, {
      cause: error,
    });
  }

  return {
    /**
     * Invoke `harness[method](...args)` in the page. What is thrown there is
     * re-thrown here with its message intact, so tests can assert on it.
     */
    call<Method extends HarnessMethod>(
      method: Method,
      ...args: HarnessCalls[Method]['args']
    ): Promise<HarnessCalls[Method]['result']> {
      return page.evaluate(
        ([name, callArgs]: [string, unknown[]]) => {
          const call = globalThis.harness?.[name];
          if (!call) throw new Error(`Harness has no method "${name}"`);
          return call(...callArgs);
        },
        [method, args] as [string, unknown[]],
      ) as Promise<HarnessCalls[Method]['result']>;
    },
    async close() {
      await browser.close();
      await server.close();
    },
  };
}
