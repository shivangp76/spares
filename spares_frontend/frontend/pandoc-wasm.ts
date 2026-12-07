import { execFileSync } from "node:child_process";
// The WebAssembly module a device that keeps a copy converts Markdown cards with (see
// src/local/pandoc.ts). `markdownConverter` picks it:
//
// - Weavon's (the default; src/local/weavonWasm.ts), a Rust rewrite of pandoc a sixth of
//   pandoc.wasm's size, from the `weavon` package pinned in package.json. `SPARES_WEAVON_WASM=<path
//   to weavon_wasm.wasm>` ships another build of it instead, such as one
//   `scripts/weavon_eval/setup.sh` made.
// - pandoc.wasm, with `SPARES_MARKDOWN_CONVERTER=pandoc`: pandoc's own WebAssembly build, of the
//   version the server runs (`PANDOC_VERSION` in scripts/setup_vps.sh, which `spares deploy`
//   installs). It is downloaded once from pandoc's releases into the cache, with its brotli and
//   gzip copies, since compressing it takes a while. Its output matches the server's exactly,
//   where Weavon follows a pandoc version of its own (`scripts/weavon_eval/README.md` has how
//   they differ).
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { brotliCompress, constants as zlibConstants, gzip } from "node:zlib";

const SETUP_VPS = fileURLToPath(new URL("../../scripts/setup_vps.sh", import.meta.url));

/** The server's pandoc version, e.g. `3.12.1`. */
export function pandocVersion(): string {
  const version = /^PANDOC_VERSION="([^"]+)"$/m.exec(readFileSync(SETUP_VPS, "utf8"))?.[1];
  if (!version) throw new Error(`No PANDOC_VERSION in ${SETUP_VPS}`);
  return version;
}

/** Where pandoc.wasm of `version` is kept once downloaded, next to `spares deploy`'s pandoc package. */
export function cachedPandocWasm(version: string): string {
  const cache = process.env.XDG_CACHE_HOME ?? join(homedir(), ".cache");
  return join(cache, "spares-deploy", `pandoc-${version}.wasm`);
}

/** The module the build ships for Markdown cards: Weavon's, unless `SPARES_MARKDOWN_CONVERTER` is `pandoc`. */
export function markdownConverter(): "weavon" | "pandoc" {
  const converter = process.env.SPARES_MARKDOWN_CONVERTER || "weavon";
  if (converter !== "weavon" && converter !== "pandoc")
    throw new Error(`SPARES_MARKDOWN_CONVERTER: ${converter} is neither weavon nor pandoc`);
  return converter;
}

/** Weavon's module, `SPARES_WEAVON_WASM`'s or else the `weavon` package's, and a hash of it for its URL. */
export function weavonWasm(): { path: string; hash: string } {
  let path = process.env.SPARES_WEAVON_WASM;
  if (path) {
    if (!existsSync(path)) throw new Error(`SPARES_WEAVON_WASM: ${path} doesn't exist`);
  } else {
    // The package exports no path to it, but has it next to its package.json
    const manifest = createRequire(import.meta.url).resolve("weavon/package.json");
    path = join(dirname(manifest), "weavon_wasm.wasm");
  }
  const hash = createHash("sha256").update(readFileSync(path)).digest("hex").slice(0, 12);
  return { path, hash };
}

/** pandoc.wasm of the server's version, with `.br` and `.gz` copies next to it, downloaded if it isn't yet. */
export async function pandocWasm(): Promise<{ version: string; path: string }> {
  const version = pandocVersion();
  const path = cachedPandocWasm(version);
  if (existsSync(path)) return { version, path };

  console.log(`Downloading pandoc ${version}'s WebAssembly build`);
  // Its name changes from release to release. With `GITHUB_TOKEN` (CI passes the job's), the API
  // counts the request against that token rather than the address, which CI runners share.
  const token = process.env.GITHUB_TOKEN;
  const release = await fetch(
    `https://api.github.com/repos/jgm/pandoc/releases/tags/${version}`,
    token ? { headers: { Authorization: `Bearer ${token}` } } : undefined,
  );
  if (!release.ok)
    throw new Error(`pandoc's release ${version}: ${release.status} ${await release.text()}`);
  const assets = (
    (await release.json()) as {
      assets: { name: string; browser_download_url: string }[];
    }
  ).assets;
  const asset = assets.find((asset) => asset.name.includes("wasm") && asset.name.endsWith(".zip"));
  if (!asset)
    throw new Error(`pandoc ${version} has no WebAssembly build. Its releases have one from 3.9.`);
  const zip = await fetch(asset.browser_download_url);
  if (!zip.ok) throw new Error(`${asset.browser_download_url}: ${zip.status}`);
  const dir = mkdtempSync(join(tmpdir(), "pandoc-wasm-"));
  let wasm: Buffer;
  try {
    writeFileSync(join(dir, asset.name), Buffer.from(await zip.arrayBuffer()));
    try {
      wasm = execFileSync("unzip", ["-p", join(dir, asset.name), "*pandoc.wasm"], {
        maxBuffer: 512 * 1024 * 1024,
      });
    } catch (err) {
      if ((err as NodeJS.ErrnoException).code === "ENOENT") {
        throw new Error(
          "`unzip` is needed to unpack pandoc.wasm (on Debian/Ubuntu: `sudo apt install unzip`).",
          { cause: err },
        );
      }
      throw err;
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  if (wasm.length === 0) throw new Error(`${asset.name} has no pandoc.wasm`);

  console.log(`Compressing pandoc ${version}'s WebAssembly build`);
  const [br, gz] = await Promise.all([
    promisify(brotliCompress)(wasm, {
      params: {
        [zlibConstants.BROTLI_PARAM_QUALITY]: zlibConstants.BROTLI_MAX_QUALITY,
        [zlibConstants.BROTLI_PARAM_SIZE_HINT]: wasm.length,
      },
    }),
    promisify(gzip)(wasm, { level: 9 }),
  ]);
  mkdirSync(join(path, ".."), { recursive: true });
  // pandoc.wasm last, since it being there means the others are too
  for (const [file, data] of [
    [`${path}.br`, br],
    [`${path}.gz`, gz],
    [path, wasm],
  ] as const) {
    writeFileSync(`${file}.tmp`, data);
    renameSync(`${file}.tmp`, file);
  }
  return { version, path };
}
