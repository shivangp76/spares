// Weavon's WebAssembly build (https://github.com/weavon/weavon, `crates/weavon-wasm`), which
// devices convert Markdown cards with unless a build ships pandoc.wasm instead (see
// pandoc-wasm.ts). It is a Rust rewrite of pandoc 3.14: a sixth of pandoc.wasm's size, it starts
// in milliseconds instead of seconds. `scripts/weavon_eval/README.md` has how it compares.
//
// Its `convert` export takes a request of its own rather than a defaults file. The options
// pandoc's names map to (`REQUEST_FIELDS`) go in it, with `metadata` overriding the card's own as
// `--metadata` does. It refuses any other field, so a web defaults file's other options are left
// out, and `unsupported` names them. Since v0.3.0, `metadata`, `variables` and most writer
// options are fields, which needs that version.
//
// The calls follow Weavon's own wrapper (`bindings/node/core.mjs`): each copies the JSON request
// into the module's memory, runs the export, and copies the result out.

/**
 * The fields of Weavon's request (`ConvertRequest` in `crates/weavon-wasm/src/api.rs`) that take
 * a pandoc option, named as in a defaults file with `-` for `_`. Those for its native mode only
 * (`media`, `clean`, `pdf_engine`, ...) are left out, as is `math`, `html_math_method`'s alias.
 */
const REQUEST_FIELDS = new Set([
  "from",
  "to",
  "standalone",
  "html_math_method",
  "toc",
  "table_of_contents",
  "toc_depth",
  "number_sections",
  "number_offset",
  "shift_heading_level_by",
  "wrap",
  "columns",
  "tab_stop",
  "strip_comments",
  "preserve_tabs",
  "ascii",
  "metadata",
  "variables",
  "highlight_style",
  "syntax_highlighting",
  "listings",
  "dpi",
  "default_image_extension",
  "section_divs",
  "email_obfuscation",
  "id_prefix",
  "identifier_prefix",
  "title_prefix",
  "top_level_division",
  "reference_links",
  "reference_location",
  "html_q_tags",
  "incremental",
  "slide_level",
  "list_of_figures",
  "list_of_tables",
  "track_changes",
  "indented_code_classes",
  "cite_method",
  "list_tables",
  "figure_caption_position",
  "table_caption_position",
]);

const fieldOf = (option: string) => option.replace(/-/g, "_");

/** The options, as a defaults file has them, that Weavon's request has no field for. */
export function unsupported(options: Record<string, unknown>): string[] {
  return Object.keys(options).filter((option) => !REQUEST_FIELDS.has(fieldOf(option)));
}

/** Weavon's request for `options`, as a defaults file has them (`cardOptions` in pandocWasm.ts). */
function request(options: Record<string, unknown>, input: string): Record<string, unknown> {
  const fields: Record<string, unknown> = { input, compat: "pandoc-3.14" };
  for (const [option, value] of Object.entries(options)) {
    const field = fieldOf(option);
    if (!REQUEST_FIELDS.has(field)) continue;
    // A defaults file may give the math method as `{method, url}`
    fields[field] =
      field === "html_math_method" && typeof value === "object" && value !== null
        ? (value as { method?: unknown }).method
        : value;
  }
  return fields;
}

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
  /** Converts a card's Markdown `source` with `options`, as a defaults file has them, leaving out those `unsupported` names. */
  convert(options: Record<string, unknown>, source: string): string;
  /** Weavon's version, e.g. `0.3.0`, and the pandoc version it follows, e.g. `3.14`. */
  version(): { weavon: string; pandoc: string };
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
    convert(options, source) {
      const bytes = encoder.encode(JSON.stringify(request(options, source)));
      return call((pointer, length) => exports.weavon_wasm_convert(pointer, length), bytes);
    },
    version() {
      const { version, pandoc_version } = JSON.parse(
        call(() => exports.weavon_wasm_version(), new Uint8Array()),
      ) as { version: string; pandoc_version: string };
      return { weavon: version, pandoc: pandoc_version };
    },
  };
}
