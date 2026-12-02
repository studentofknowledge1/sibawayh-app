import { afterEach, describe, expect, it, vi } from "vitest";
import * as api from "./api";

function answer(status: number, body: unknown) {
  const f = vi.fn(async (_url: string, _init?: RequestInit) => new Response(JSON.stringify(body), { status }));
  vi.stubGlobal("fetch", f);
  return f;
}

describe("the API module", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    api.setBase("");
  });

  it("goes to the page's own origin in a browser", () => {
    expect(api.apiBase()).toBe("");
  });

  it("encodes the query and leaves the unset values out", async () => {
    api.setBase("sibawayh://localhost");
    const f = answer(200, {});
    await api.lookup("ك ت ب");
    await api.page("lisan", 12);
    await api.page("lisan", 12, {
      quote_page: 12,
      start_b: 3,
      end_page: 13,
      end_b: 9,
    });
    await api.hits("lisan", "تحتاج", 20);
    expect(f.mock.calls.map((c) => c[0])).toEqual([
      "sibawayh://localhost/v1/lookup?q=%D9%83+%D8%AA+%D8%A8",
      "sibawayh://localhost/v1/books/lisan/pages/12",
      "sibawayh://localhost/v1/books/lisan/pages/12?quote_page=12&start_b=3&end_page=13&end_b=9",
      "sibawayh://localhost/v1/books/lisan/hits?q=%D8%AA%D8%AD%D8%AA%D8%A7%D8%AC&offset=20&limit=20",
    ]);
  });

  it("posts JSON", async () => {
    const f = answer(200, { query: "كتب", at: "2026-11-24T00:00:00Z" });
    await api.addHistory("كتب");
    const init = f.mock.calls[0][1]!;
    expect(f.mock.calls[0][0]).toBe("/v1/history");
    expect(init.method).toBe("POST");
    expect(new Headers(init.headers).get("Content-Type")).toBe("application/json");
    expect(init.body).toBe('{"query":"كتب"}');
  });

  it("sends the parts picked for an export or an import, and only those", async () => {
    const f = answer(200, {});
    await api.exportData({ translations: "all", bookmarks: true, history: false, settings: false });
    await api.exportData({ translations: null, settings: true });
    await api.importData({ translations: "en,fr" }, { format: "sibawayh-user-data", version: 1 });
    expect(f.mock.calls.map((c) => c[0])).toEqual([
      "/v1/export?translations=all&bookmarks=true",
      "/v1/export?settings=true",
      "/v1/import?translations=en%2Cfr",
    ]);
    expect(f.mock.calls[2][1]!.method).toBe("POST");
    expect(f.mock.calls[2][1]!.body).toBe('{"format":"sibawayh-user-data","version":1}');
  });

  it("finds the parts a file chosen to import holds, each in its form; none in what is no such file", () => {
    const none = { translations: false, bookmarks: false, history: false, settings: false };
    for (const file of [{}, [], null, "x", 1, { translations: "x" }, { history: {} }, { settings: [] }, { settings: null }])
      expect(api.partsHeld(file), JSON.stringify(file)).toEqual(none);
    expect(api.partsHeld({ format: "sibawayh-user-data", version: 1, bookmarks: [], history: [] })).toEqual({
      ...none,
      bookmarks: true,
      history: true,
    });
    expect(api.partsHeld({ translations: [], bookmarks: [], history: [], settings: { interface: {} } })).toEqual({
      translations: true,
      bookmarks: true,
      history: true,
      settings: true,
    });
  });

  it("tells an export of this app by its format from a file made by hand", () => {
    expect(api.exported({ format: "sibawayh-user-data", version: 1, history: [] })).toBe(true);
    for (const file of [{ history: [] }, { format: "other", history: [] }, { format: null }, [], null, "sibawayh-user-data"])
      expect(api.exported(file), JSON.stringify(file)).toBe(false);
  });

  it("reads a node's translations, or all of them; changes only the settings given", async () => {
    const f = answer(200, {});
    await api.translations("d5d1d200-721d-531f-bbb3-e41a2cd97160");
    await api.translations();
    await api.setSettings({ interface: { font_size: 24 } });
    expect(f.mock.calls.map((c) => c[0])).toEqual([
      "/v1/translations?target=d5d1d200-721d-531f-bbb3-e41a2cd97160",
      "/v1/translations",
      "/v1/settings",
    ]);
    expect(f.mock.calls[2][1]!.body).toBe('{"interface":{"font_size":24}}');
  });

  it("throws the API's error with its code and message", async () => {
    answer(404, { error: "not_found", message: "no such word" });
    const e = await api.word("x").catch((e: unknown) => e);
    expect(e).toBeInstanceOf(api.ApiError);
    expect(e).toMatchObject({
      status: 404,
      code: "not_found",
      message: "no such word",
    });
  });
});

describe("the export in the app's window (src-tauri/src/export.rs)", () => {
  afterEach(() => vi.doUnmock("@tauri-apps/api/core"));

  async function withInvoke(answer: (cmd: string, args: unknown) => Promise<unknown>) {
    vi.resetModules();
    const invoke = vi.fn(answer);
    vi.doMock("@tauri-apps/api/core", () => ({ invoke, isTauri: () => true, convertFileSrc: (p: string) => p }));
    return { api: await import("./api"), invoke };
  }

  it("asks the shell to save the parts picked, as the export's query: the path, or null when cancelled", async () => {
    const { api: app, invoke } = await withInvoke(async () => "/home/u/sibawayh-user-data.json");
    expect(app.inApp()).toBe(true);
    expect(await app.saveExport({ translations: "en,fr", history: true })).toBe("/home/u/sibawayh-user-data.json");
    expect(invoke).toHaveBeenCalledWith("export_user_data", { query: "translations=en%2Cfr&history=true" });
    invoke.mockImplementation(async () => null);
    expect(await app.saveExport({ settings: true })).toBeNull();
  });

  it("throws the shell's error body as an ApiError", async () => {
    const { api: app } = await withInvoke(async () => {
      throw { error: "not_saved", message: "permission denied" };
    });
    const e = await app.saveExport({ bookmarks: true }).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(app.ApiError);
    expect(e).toMatchObject({ code: "not_saved", message: "permission denied" });
  });
});
