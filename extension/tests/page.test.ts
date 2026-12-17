// @vitest-environment jsdom
import { it, expect, vi, afterEach } from "vitest";
import { inspectPage } from "../src/inspect";
import type { BrowserRequest } from "../src/protocol.generated";
function request(
  op: BrowserRequest["op"],
  selector: string | null = null,
  fields?: BrowserRequest["fields"],
  point: BrowserRequest["point"] = null,
) {
  return inspectPage({
    id: "1",
    op,
    version: 1,
    tab: 1,
    expected_url: location.href,
    selector,
    point,
    fields,
  });
}
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});
function fixture(html: string) {
  const doc = new DOMParser().parseFromString(html, "text/html");
  vi.stubGlobal("document", doc);
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(
    new DOMRect(10, 15, 100, 50),
  );
  // jsdom has no layout engine or innerText implementation.
  for (const el of doc.querySelectorAll("*")) {
    Object.defineProperty(el, "innerText", { get: () => el.textContent });
  }
  return doc;
}
it("groups visible product data without leaking hidden fields or executing link URLs", () => {
  fixture(`<article data-asin="B000000001">
    <h2 hidden>Hidden</h2><h2>Clock</h2><span aria-label="4 stars"></span>
    <input type="password"><img src="https://example.org/a.png" alt="Clock">
    <a href="https://www.amazon.com/dp/B000000001">Product</a></article>
    <article><h2>Watch</h2><a href="javascript:void(0)">Invalid</a></article>`);
  const result = request("records", "article", {
    card: ":scope",
    title: "h2",
    stars: "span",
    image: "img",
    link: "a",
    secret: "input",
  });
  expect(result).toMatchObject({
    truncated: false,
    rows: [
      {
        card: { asin: "B000000001" },
        title: { text: "Clock" },
        stars: { label: "4 stars" },
        image: { src: "https://example.org/a.png" },
        link: { href: "https://www.amazon.com/dp/B000000001" },
      },
      { title: { text: "Watch" } },
    ],
  });
  expect(result).not.toHaveProperty("rows.0.secret");
  expect(result).not.toHaveProperty("rows.1.link.href");
  expect(result).not.toHaveProperty("rows.1.stars");
});
it("bounds reviews and rejects invalid field queries", () => {
  fixture(("<article><p>" + "X".repeat(9000) + "</p></article>").repeat(110));
  expect(request("records", "article", { body: "p" })).toMatchObject({
    truncated: true,
  });
  expect(
    request("records", "article:first-child", { body: "p" }),
  ).toMatchObject({
    rows: [{ body: { text: "X".repeat(8192), truncated: true } }],
  });
  expect(() => request("records", "article", {})).toThrow();
  expect(() => request("records", "article", { constructor: "a" })).toThrow();
  expect(() =>
    request("records", "article", { a: "x".repeat(1025) }),
  ).toThrow();
});
it("checks the actual hit before allowing a native click", () => {
  const doc = fixture(
    '<form><input type="hidden" name="ASIN" value="B000000001"><button id="add">Add</button><button id="other">Other</button></form>',
  );
  const selector = 'form:has(input[name="ASIN"][value="B000000001"]) #add';
  const hit = vi
    .fn()
    .mockReturnValueOnce(doc.querySelector("#add"))
    .mockReturnValueOnce(doc.querySelector("#other"));
  Object.defineProperty(doc, "elementFromPoint", { value: hit });
  expect(request("guard", selector, undefined, [10, 10])).toMatchObject({
    matches: true,
  });
  expect(request("guard", selector, undefined, [10, 10])).toMatchObject({
    matches: false,
  });
});
it("rejects unrecognized operations and oversized selectors", () => {
  expect(() => request("script" as never)).toThrow();
  expect(() => request("rect", "x".repeat(1025))).toThrow();
});
it("rejects a navigation between authorization and inspection", () => {
  expect(() =>
    inspectPage({
      version: 1,
      id: "1",
      op: "text",
      tab: 1,
      selector: null,
      point: null,
      expected_url: "https://different.invalid/",
    }),
  ).toThrow("Document changed");
});
it("returns metadata for a page with no selectable elements", () => {
  expect(request("page")).toMatchObject({
    url: location.href,
    title: document.title,
  });
  expect(request("guard")).toMatchObject({
    hit: true,
    editable: false,
    frame: false,
  });
  expect(request("elements")).toEqual([]);
  expect(request("rect")).toBeNull();
});
