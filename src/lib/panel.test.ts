import tauri from "../../src-tauri/tauri.conf.json?raw";
import { afterEach, describe, expect, it, vi } from "vitest";
import { COPIED_MS, copied, copy, loadMarks, marks, panel, toggleMark } from "./panel.svelte";

/** A fetch answering each call from `answers` in turn, keeping what was asked. */
function serve(answers: [number, unknown][]): string[] {
  const asked: string[] = [];
  vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
    asked.push(`${init?.method ?? "GET"} ${url}`);
    const [status, body] = answers.shift()!;
    return new Response(JSON.stringify(body), { status });
  });
  return asked;
}

describe("the tree's bookmark star", () => {
  afterEach(() => vi.unstubAllGlobals());
  const word = { kind: "word" as const, id: "6d1c0a52-0000-5000-8000-000000000001" };
  const listed = [{ mark: word, label: "كَتَبَ", at: "2026-11-30T00:00:00.000Z" }];

  it("knows the items and words bookmarked, by UUID, pages aside", async () => {
    serve([[200, [...listed, { mark: { kind: "page", book: "ayn", page: 3 }, at: "2026-11-30T00:00:00.000Z" }]]]);
    await loadMarks();
    expect([...marks.ids]).toEqual([word.id]);
  });

  it("removes the bookmark of a node bookmarked, and bookmarks one that is not", async () => {
    marks.ids = new Set([word.id]);
    let asked = serve([[200, listed[0]]]);
    await toggleMark(word);
    expect(asked).toEqual(["POST /v1/bookmarks/delete"]);
    expect(panel.notice).toEqual({ key: "unbookmarked" });

    marks.ids = new Set();
    asked = serve([[200, listed[0]]]);
    await toggleMark(word);
    expect(asked).toEqual(["POST /v1/bookmarks"]);
    expect(panel.notice).toEqual({ key: "bookmarked" });
  });

  it("bookmarks again a node whose bookmark is gone already (user.db changed by another program)", async () => {
    marks.ids = new Set([word.id]);
    const asked = serve([
      [404, { error: "not_found", message: "not bookmarked" }],
      [200, listed[0]],
    ]);
    await toggleMark(word);
    expect(asked).toEqual(["POST /v1/bookmarks/delete", "POST /v1/bookmarks"]);
    expect(panel.notice).toEqual({ key: "bookmarked" });
  });
});

describe("«نُسخ.» after a copy", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });
  const at = { top: 100, bottom: 120, left: 10, right: 40 } as DOMRect;
  const from = { getBoundingClientRect: () => at, isConnected: true } as Element;
  const clipboard = (writeText: () => Promise<void>) => vi.stubGlobal("navigator", { clipboard: { writeText } });

  it("is shown where the control was for COPIED_MS, then gone; never in the bar", async () => {
    vi.useFakeTimers();
    clipboard(async () => {});
    panel.notice = { key: "nothingSelected" };
    await copy("نص", from);
    expect(copied.shown?.at).toBe(at);
    expect(panel.notice).toBeUndefined();
    vi.advanceTimersByTime(COPIED_MS - 1);
    expect(copied.shown).toBeDefined();
    vi.advanceTimersByTime(1);
    expect(copied.shown).toBeUndefined();
  });

  it("a second copy starts its own time; a copy that fails is said in the bar, no bubble", async () => {
    vi.useFakeTimers();
    clipboard(async () => {});
    await copy("نص", from);
    const first = copied.shown!.n;
    vi.advanceTimersByTime(COPIED_MS - 100);
    await copy("نص", from);
    expect(copied.shown!.n).toBe(first + 1);
    vi.advanceTimersByTime(200);
    expect(copied.shown).toBeDefined();
    clipboard(() => Promise.reject(new Error("denied")));
    await copy("نص", from);
    expect(copied.shown).toBeUndefined();
    expect(panel.notice).toHaveProperty("error");
  });
});

describe("the window", () => {
  it("is never smaller than 900 × 600, the size the screens are laid out for (e2e/tests/ui-narrow.spec.ts)", () => {
    const conf = JSON.parse(tauri);
    const [w] = conf.app.windows;
    expect([w.minWidth, w.minHeight]).toEqual([900, 600]);
  });
});
