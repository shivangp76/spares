// Weavon's WebAssembly build (https://github.com/weavon/weavon, `crates/weavon-wasm`), an
// experimental stand-in for pandoc.wasm that a build opts into with `SPARES_WEAVON_WASM` (see
// pandoc-wasm.ts). It is a Rust rewrite of pandoc 3.13: a ninth of pandoc.wasm's size, it starts
// in milliseconds instead of seconds. `scripts/weavon_eval/README.md` has how it compares.
//
// Its `convert` export takes a fixed set of fields, not the options of a defaults file, so the
// metadata the server passes with `--metadata` (`cardOptions` in pandocWasm.ts) goes in a YAML
// block after the card's source, where it overrides the card's own as `--metadata` does. A web
// defaults file's other options can't be applied, and Weavon has no log of warnings.
//
// The calls follow Weavon's own wrapper (`bindings/node/core.mjs`): each copies the JSON request
// into the module's memory, runs the export, and copies the result out.
import { stringify } from "yaml";

interface Exports {
  memory: WebAssembly.Memory;
  weavon_wasm_alloc(length: number): number;
  weavon_wasm_dealloc(pointer: number, length: number): void;
  weavon_wasm_result_code(result: number): number;
  weavon_wasm_result_ptr(result: number): number;
  weavon_wasm_result_len(result: number): number;
  weavon_wasm_result_free(result: number): void;
  weavon_wasm_version(): number;
  weavon_wasm_convert(pointer: number, length: number): number;
}

export interface Weavon {
  /** Converts a card's Markdown `source` to the standalone HTML the server writes, with `metadata` overriding the card's. */
  convert(source: string, metadata: Record<string, unknown>): string;
  /** Weavon's version and the pandoc version it follows, e.g. `0.2.0 (pandoc 3.13)`. */
  version(): string;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });

/** Starts Weavon from its compiled module. */
export async function startWeavon(module: WebAssembly.Module): Promise<Weavon> {
  // Its Rust dependencies link `wasm-bindgen` functions that conversions never call
  const imports: Record<string, Record<string, () => never>> = {};
  for (const { module: name, name: field, kind } of WebAssembly.Module.imports(module)) {
    if (kind !== "function" || !name.startsWith("__wbindgen"))
      throw new Error(`Weavon's module needs the import ${name}.${field}`);
    (imports[name] ??= {})[field] = () => {
      throw new Error(`Weavon called ${name}.${field}`);
    };
  }
  const instance = await WebAssembly.instantiate(module, imports);
  const exports = instance.exports as unknown as Exports;

  const call = (run: (pointer: number, length: number) => number, request: Uint8Array): string => {
    let pointer = 0;
    let result = 0;
    try {
      if (request.length > 0) {
        pointer = exports.weavon_wasm_alloc(request.length) >>> 0;
        if (pointer === 0) throw new Error("Weavon couldn't allocate memory");
        new Uint8Array(exports.memory.buffer, pointer, request.length).set(request);
      }
      result = run(pointer, request.length) >>> 0;
      const code = exports.weavon_wasm_result_code(result);
      const length = exports.weavon_wasm_result_len(result) >>> 0;
      const data = new Uint8Array(
        exports.memory.buffer,
        exports.weavon_wasm_result_ptr(result) >>> 0,
        length,
      ).slice();
      const text = decoder.decode(data);
      // Errors come as JSON with a `message`
      if (code !== 0) {
        let message = text;
        try {
          message = (JSON.parse(text) as { message?: string }).message ?? text;
        } catch {
          // Not JSON: the text is the message
        }
        throw new Error(`Weavon: ${message}`);
      }
      return text;
    } finally {
      if (result !== 0) exports.weavon_wasm_result_free(result);
      if (pointer !== 0) exports.weavon_wasm_dealloc(pointer, request.length);
    }
  };

  return {
    convert(source, metadata) {
      const input = `${source}\n\n---\n${stringify(metadata)}---\n`;
      const request = encoder.encode(
        JSON.stringify({
          input,
          from: "markdown",
          to: "html5",
          standalone: true,
          compat: "pandoc-3.13",
          math: "mathml",
        }),
      );
      return call((pointer, length) => exports.weavon_wasm_convert(pointer, length), request);
    },
    version() {
      const { version, pandoc_version } = JSON.parse(
        call(() => exports.weavon_wasm_version(), new Uint8Array()),
      ) as { version?: string; pandoc_version?: string };
      return `${version} (pandoc ${pandoc_version})`;
    },
  };
}
