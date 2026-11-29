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
const FORBIDDEN_TYPST_ELEMENTS = new Set([
  "script",
  "iframe",
  "object",
  "embed",
  "applet",
  "base",
  "meta",
  "link",
  "form",
  "noscript",
  "noembed",
  "textarea",
  "xmp",
  "template",
  "title",
  "desc",
  "animate",
  "set",
  "animatetransform",
  "animatemotion",
  "handler",
]);
const FOREIGN_OBJECT_ATTRS = new Set(["x", "y", "width", "height"]);
const TSEL_STYLE = /^\s*font-size:\s*\d+(?:\.\d+)?px\s*;?\s*$/i;

function isSafeTypstHref(href: string): boolean {
  const trimmed = href.trim();
  if (!trimmed || trimmed.startsWith("#")) return true;
  if (audioLinkPath(trimmed) !== null) return true;
  const base =
    typeof window !== "undefined" && /^https?:\/\//i.test(window.location.href)
      ? window.location.href
      : "http://app.invalid/";
  return openableUrl(trimmed, base) !== null;
}

/**
 * Strips executable content from Typst-compiled SVGs before they are placed in the DOM:
 * parses as HTML (matching `dangerouslySetInnerHTML`, since `typst-ts-renderer` embeds a
 * `<script>` block with unescaped `&&` that fails strict `image/svg+xml` parsing), removes
 * `<script>` and other active elements, restricts `<foreignObject>` to Typst's plain `.tsel`
 * text-selection layer, strips all `on*` event handler attributes (such as those
 * `typst-ts-renderer` emits for `#link("@typst:...")`), and strips unsafe `href`/`xlink:href`
 * values.
 */
export function sanitizeTypstSvg(svg: string): string {
  if (!svg || typeof DOMParser === "undefined") return svg;
  const doc = new DOMParser().parseFromString(svg, "text/html");
  const root = doc.body.querySelector("svg");
  if (!root) return "";
  for (const el of [root, ...Array.from(root.querySelectorAll("*"))]) {
    if (!el.isConnected) continue;
    const tag = el.localName.toLowerCase();
    if (FORBIDDEN_TYPST_ELEMENTS.has(tag)) {
      el.remove();
      continue;
    }
    if (tag === "style") {
      const css = el.textContent ?? "";
      if (css.includes("<")) {
        el.remove();
        continue;
      }
      if (el.childElementCount > 0) el.textContent = css;
    }
    if (tag === "foreignobject") {
      const child = el.children.length === 1 ? el.children[0] : null;
      if (
        !child ||
        child.childElementCount > 0 ||
        !child.classList.contains("tsel")
      ) {
        el.remove();
        continue;
      }
      for (const attr of Array.from(el.attributes)) {
        if (!FOREIGN_OBJECT_ATTRS.has(attr.name.toLowerCase())) {
          el.removeAttribute(attr.name);
        }
      }
      const div = doc.createElement("div");
      div.className = "tsel";
      const style = child.getAttribute("style");
      if (style && TSEL_STYLE.test(style)) {
        div.setAttribute("style", style.trim());
      }
      div.textContent = child.textContent ?? "";
      el.replaceChildren(div);
      continue;
    }
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      if (name.startsWith("on")) {
        el.removeAttribute(attr.name);
        continue;
      }
      if (name === "href" || name === "xlink:href") {
        const val = attr.value.trim();
        const allowed =
          tag === "a"
            ? isSafeTypstHref(val)
            : tag === "image"
              ? val.startsWith("#") || /^data:image\//i.test(val)
              : val.startsWith("#");
        if (!allowed) {
          el.removeAttribute(attr.name);
          el.removeAttributeNS(XLINK, "href");
          el.removeAttribute("href");
        }
      }
    }
  }
  return root.outerHTML;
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
