// Converts the Markdown cards of notes changed on this device, for pandoc.ts, with Weavon
// (weavonWasm.ts), or with pandoc (pandocWasm.ts) in a build that ships pandoc.wasm instead (see
// pandoc-wasm.ts). A worker of its own: with pandoc a card takes 20–150 ms, which would make the
// page jank, and the copy's worker answers the database calls a review waits on. The converter
// starts once, at the first card, and answers every card after it. Each start and conversion is
// timed at the `debug` console level, to compare the two on a phone through Safari's Web Inspector.
import { parse } from "yaml";

import { cardOptions, startPandoc } from "./pandocWasm";
import { startWeavon, unsupported } from "./weavonWasm";

export interface PandocRequest {
  id: number;
  source: string;
  /** The converter's module, as the copy keeps it in `cache` */
  wasmUrl: string;
  cache: string;
  /** The server's pandoc version and web defaults file (`pandoc_config` in spares_wasm) */
  serverVersion: string | null;
  webDefaults: string | null;
  /** Which module `wasmUrl` is (`__MARKDOWN_CONVERTER__`) */
  converter: "pandoc" | "weavon";
}

/** Converts a card's source with the server's options (`cardOptions`), giving its HTML. */
interface Converter {
  convert(options: Record<string, unknown>, source: string): string;
}

export type PandocResponse = { id: number; html: string } | { id: number; error: string };

let pandoc: Promise<Converter> | null = null;
let options: {
  webDefaults: string | null;
  options: Record<string, unknown>;
} | null = null;

async function load({
  wasmUrl,
  cache,
  serverVersion,
  converter,
}: PandocRequest): Promise<Converter> {
  // Only the copy's own: it downloads it with its files, and a card shows as `marked` has it until then
  const response = await (await caches.open(cache)).match(wasmUrl);
  if (!response) throw new Error(`${wasmUrl} hasn't been downloaded yet`);
  const started = performance.now();
  const module = await WebAssembly.compileStreaming(response.clone()).catch(async () =>
    WebAssembly.compile(await response.arrayBuffer()),
  );
  const compiled = performance.now();
  let result: Converter;
  // What the device converts with, and the pandoc version that follows
  let version: string;
  let pandocVersion: string;
  if (converter === "weavon") {
    const weavon = await startWeavon(module);
    const versions = weavon.version();
    version = `Weavon ${versions.weavon}, which follows pandoc ${versions.pandoc},`;
    pandocVersion = versions.pandoc;
    let warned = false;
    result = {
      convert(options, source) {
        const left = unsupported(options);
        if (left.length > 0 && !warned) {
          warned = true;
          console.warn(
            `Weavon leaves out these options of the web defaults file: ${left.join(", ")}`,
          );
        }
        return weavon.convert(options, source);
      },
    };
  } else {
    const pandoc = await startPandoc(module);
    pandocVersion = pandoc.version();
    version = `pandoc ${pandocVersion}`;
    result = {
      convert(options, source) {
        const converted = pandoc.convert(options, source);
        if (converted.stdout === "")
          throw new Error(converted.stderr.trim() || "pandoc wrote nothing");
        return converted.stdout;
      },
    };
  }
  console.debug(
    `[${converter}] compiled in ${Math.round(compiled - started)} ms, started in ${Math.round(performance.now() - compiled)} ms`,
  );
  // Still used: the server's render replaces its HTML after the next sync
  if (serverVersion !== null && pandocVersion !== serverVersion) {
    console.warn(
      `This device converts Markdown cards with ${version}, and the server renders them with pandoc ${serverVersion}.`,
    );
  }
  return result;
}

function optionsFor(webDefaults: string | null): Record<string, unknown> {
  if (options?.webDefaults !== webDefaults) {
    const parsed = webDefaults === null ? null : (parse(webDefaults) as unknown);
    if (parsed !== null && (typeof parsed !== "object" || Array.isArray(parsed)))
      throw new Error("The web defaults file is not a YAML mapping");
    options = {
      webDefaults,
      options: cardOptions(parsed as Record<string, unknown> | null),
    };
  }
  return options.options;
}

self.onmessage = async ({ data }: MessageEvent<PandocRequest>) => {
  const { id } = data;
  try {
    // Tried again for the next card if it failed, e.g. before pandoc.wasm was downloaded
    pandoc ??= load(data).catch((e) => {
      pandoc = null;
      throw e;
    });
    const converter = await pandoc;
    const started = performance.now();
    const html = converter.convert(optionsFor(data.webDefaults), data.source);
    console.debug(
      `[${data.converter}] converted a card in ${Math.round(performance.now() - started)} ms`,
    );
    self.postMessage({ id, html } satisfies PandocResponse);
  } catch (e) {
    // pandoc may be left in a bad state by a trap, so the next card starts it again
    if (e instanceof WebAssembly.RuntimeError) pandoc = null;
    self.postMessage({
      id,
      error: e instanceof Error ? e.message : String(e),
    } satisfies PandocResponse);
  }
};
