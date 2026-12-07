/// <reference types="vite/client" />

/** Where the build has the Markdown converter's module (see pandoc-wasm.ts), e.g. `/pandoc/weavon-<hash>.wasm` or `/pandoc/pandoc-3.12.1.wasm` */
declare const __PANDOC_WASM__: string;

/** What `__PANDOC_WASM__` is: Weavon's module, or pandoc's in a build with `SPARES_MARKDOWN_CONVERTER=pandoc` (see pandoc-wasm.ts) */
declare const __MARKDOWN_CONVERTER__: "pandoc" | "weavon";

/** Where the demo loads the Typst compiler's WebAssembly module from, or null to load the build's (see vite.config.ts) */
declare const __TYPST_COMPILER_CDN_URL__: string | null;

/** What the demo was built from (see `demoBuildInfo` in vite.config.ts) */
interface DemoBuildInfo {
  /** The commit's full id, or null if neither git nor jj could say */
  commit: string | null;
  /** When it was committed, as ISO 8601 */
  committed: string | null;
  /** The crates' version, from spares_server/Cargo.toml */
  version: string | null;
  /** When the demo was built, as ISO 8601 */
  built: string;
}

/** What the demo was built from, or null outside the demo (see vite.config.ts) */
declare const __DEMO_BUILD__: DemoBuildInfo | null;
