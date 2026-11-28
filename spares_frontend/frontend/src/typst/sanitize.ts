import { audioLinkPath } from "../audio";
import { openableUrl } from "../links";

const XLINK = "http://www.w3.org/1999/xlink";
const FORBIDDEN_ELEMENTS = [
  "script",
  "foreignObject",
  "iframe",
  "object",
  "embed",
];

function isSafeTypstHref(href: string): boolean {
  const trimmed = href.trim();
  if (!trimmed || trimmed.startsWith("#")) return true;
  if (audioLinkPath(trimmed) !== null) return true;
  const base =
    typeof window !== "undefined"
      ? window.location.href
      : "http://app.invalid/";
  return openableUrl(trimmed, base) !== null;
}

/**
 * Strips executable content from Typst-compiled SVGs before they are placed in the DOM:
 * removes `<script>` / `<foreignObject>` elements, all `on*` event handler attributes (such as
 * those typst-ts-renderer emits for `#link("@typst:...")`), and any `href`/`xlink:href` that is
 * not an internal `#` fragment, an audio clip link, or an `openableUrl`.
 */
export function sanitizeTypstSvg(svg: string): string {
  if (!svg || typeof DOMParser === "undefined") return svg;
  const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
  if (doc.querySelector("parsererror")) return "";
  for (const tag of FORBIDDEN_ELEMENTS) {
    for (const el of Array.from(doc.getElementsByTagName(tag))) {
      el.remove();
    }
  }
  for (const el of Array.from(doc.querySelectorAll("*"))) {
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      if (name.startsWith("on")) {
        el.removeAttribute(attr.name);
        continue;
      }
      if (
        (name === "href" || name === "xlink:href") &&
        el.localName.toLowerCase() === "a" &&
        !isSafeTypstHref(attr.value)
      ) {
        el.removeAttribute(attr.name);
        el.removeAttributeNS(XLINK, "href");
      }
    }
  }
  return new XMLSerializer().serializeToString(doc.documentElement);
}

/**
 * Sanitizes an image-occlusion clozes SVG before loading it into the embedded SVG-Edit iframe:
 * strips active elements, `on*` handlers, unsafe links, and HTML delimiters in `<title>` text
 * or element `id`s (which SVG-Edit interpolates into `innerHTML`).
 */
export function sanitizeOcclusionSvg(svg: string): string {
  if (!svg || typeof DOMParser === "undefined") return svg;
  const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
  if (doc.querySelector("parsererror")) return svg;
  for (const tag of FORBIDDEN_ELEMENTS) {
    for (const el of Array.from(doc.getElementsByTagName(tag))) {
      el.remove();
    }
  }
  for (const el of Array.from(doc.querySelectorAll("*"))) {
    if (el.localName.toLowerCase() === "title" && el.textContent) {
      el.textContent = el.textContent.replace(/[<>"']/g, "");
    }
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      if (name.startsWith("on")) {
        el.removeAttribute(attr.name);
        continue;
      }
      if (name === "id") {
        const cleaned = attr.value.replace(/[<>"'&]/g, "");
        if (cleaned !== attr.value) el.setAttribute("id", cleaned);
        continue;
      }
      if (name === "href" || name === "xlink:href") {
        const val = attr.value.trim();
        const tag = el.localName.toLowerCase();
        const allowed =
          val.startsWith("#") ||
          (tag === "image" &&
            (val.startsWith("data:image/") || val.startsWith("blob:")));
        if (!allowed) {
          el.removeAttribute(attr.name);
          el.removeAttributeNS(XLINK, "href");
        }
      }
    }
  }
  return new XMLSerializer().serializeToString(doc.documentElement);
}
