import type { BrowserRequest } from "./protocol.generated";
// Runs in the isolated world. All dependencies must stay inside this function.
export function inspectPage(request: BrowserRequest) {
  const { op, selector, point } = request;
  if (selector && selector.length > 1024) throw Error("Selector too long");
  const doc = document;
  const url = location.href;
  if (request.expected_url !== url) throw Error("Document changed");
  const focused = doc.hasFocus() && doc.visibilityState === "visible";
  const el = doc.activeElement;
  const frame = el?.matches("iframe,frame,object,embed") ?? false;
  const base = {
    url,
    focused,
    ready: doc.readyState !== "loading",
    document: String(performance.timeOrigin),
    frame,
    width: innerWidth,
    height: innerHeight,
    scale: devicePixelRatio,
    editable: !!el?.matches(
      "textarea:not(:disabled):not([readonly]),input:not(:disabled):not([readonly]):not([type=password]):not([type=file]):not([type=hidden]),[contenteditable=true]",
    ),
  };
  if (op === "guard") {
    const node = point ? doc.elementFromPoint(...point) : null;
    const control = selector && node?.closest(selector);
    return {
      ...base,
      matches: !!control && !control.matches(":disabled,[aria-disabled=true]"),
      hit:
        !point ||
        (!!node &&
          !node.closest(
            "iframe,frame,object,embed,input[type=file],input[type=password]",
          )),
    };
  }
  if (op === "page") return { ...base, title: doc.title.slice(0, 1024) };
  if (op === "focus") return focused;
  if (op === "url") return url;
  if (op === "title") return doc.title.slice(0, 1024);
  if (op === "text") return doc.body?.innerText.slice(0, 60000) ?? "";
  if (op === "records") {
    const fields = Object.entries(request.fields ?? {});
    if (
      !selector ||
      !fields.length ||
      fields.length > 24 ||
      fields.some(
        ([key, css]) =>
          !/^[a-zA-Z0-9_-]{1,70}$/.test(key) ||
          ["__proto__", "constructor", "prototype"].includes(key) ||
          !css ||
          css.length > 1024,
      )
    )
      throw Error("Invalid records selector or fields");
    const visible = (node: Element) => {
      const { width, height } = node.getBoundingClientRect();
      return (
        width > 0 &&
        height > 0 &&
        getComputedStyle(node).visibility === "visible" &&
        !node.closest(
          "script,style,template,input[type=hidden],input[type=password],[hidden]",
        )
      );
    };
    const webUrl = (value?: string) => {
      if (!value || value.length > 2048 || !/^https?:\/\//i.test(value)) return;
      const link = new URL(value);
      if (!link.username && !link.password) return link.href;
    };
    const describe = (node: Element) => {
      const { x, y, width, height } = node.getBoundingClientRect();
      const label =
        node.getAttribute("aria-label") ||
        node.getAttribute("alt") ||
        node.getAttribute("title");
      const text =
        node instanceof HTMLSelectElement
          ? node.selectedOptions[0]?.label
          : node instanceof HTMLElement &&
              !node.matches("input,textarea,[contenteditable]")
            ? node.innerText
            : undefined;
      const asin =
        node.getAttribute("data-asin") || node.getAttribute("data-defaultasin");
      const href =
        node instanceof HTMLAnchorElement ? webUrl(node.href) : undefined;
      const src =
        node instanceof HTMLImageElement
          ? webUrl(node.currentSrc || node.src)
          : undefined;
      return {
        rect: { x, y, width, height },
        ...(label && { label: label.slice(0, 512) }),
        ...(text && { text: text.slice(0, 8192) }),
        ...(asin && /^[a-z0-9]{10}$/i.test(asin) && { asin }),
        ...(href && { href }),
        ...(src && { src }),
        ...(node.matches(
          ":checked,[aria-checked=true],[aria-selected=true],[aria-pressed=true]",
        ) && { selected: true }),
        ...(node.matches(":disabled,[aria-disabled=true]") && {
          disabled: true,
        }),
        ...(((text && text.length > 8192) || (label && label.length > 512)) && {
          truncated: true,
        }),
      };
    };
    const rows = [];
    let truncated = false;
    let remaining = 512 * 1024;
    const encoder = new TextEncoder();
    for (const container of doc.querySelectorAll(selector)) {
      if (!visible(container)) continue;
      if (rows.length >= 100) {
        truncated = true;
        break;
      }
      const row: Record<string, ReturnType<typeof describe>> = {};
      for (const [name, css] of fields) {
        const match =
          css === ":scope"
            ? container
            : Array.from(container.querySelectorAll(css)).find(visible);
        if (match) row[name] = describe(match);
      }
      if (!Object.keys(row).length) continue;
      remaining -= encoder.encode(JSON.stringify(row)).length;
      if (remaining < 0) {
        truncated = true;
        break;
      }
      rows.push(row);
    }
    return { ...base, rows, truncated };
  }
  if (op !== "rect" && op !== "elements") throw Error("Unknown operation");
  const nodes = doc.querySelectorAll(
    selector || "a,button,input,textarea,select,[role],[contenteditable=true]",
  );
  const rows = [];
  for (const node of nodes) {
    const { x, y, width, height } = node.getBoundingClientRect();
    if (!width || !height || getComputedStyle(node).visibility !== "visible")
      continue;
    const label =
      node.getAttribute("aria-label") ||
      node.getAttribute("placeholder") ||
      (node instanceof HTMLElement ? node.innerText : "");
    rows.push({
      tag: node.localName,
      role: node.getAttribute("role")?.slice(0, 64),
      label: (label || "").slice(0, 240),
      rect: { x, y, width, height },
    });
    if (rows.length === (op === "rect" ? 1 : 150)) break;
  }
  return op === "rect" ? (rows[0]?.rect ?? null) : rows;
}
