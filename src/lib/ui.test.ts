import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, type Theme } from "./api";
import {
  change,
  closeWelcome,
  load,
  loopback,
  nextTheme,
  PORT,
  reason,
  type Said,
  serve,
  SIZE,
  strings,
  t,
  ui,
  welcome,
  within,
} from "./ui.svelte";

describe("the settings", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("shows a change as the API answers it, and nothing when the API refuses it", async () => {
    const settings = (i: object) => ({ loopback: { enabled: false, port: 28461 }, interface: i });
    const kept = { language: "en", font: "Amiri", font_size: 20, theme: "dark", view: "advanced", translation_language: "fr" };
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(settings(kept)), { status: 200 }));
    await change({ language: "en" });
    expect({ ...ui }).toEqual(kept);
    expect(t().search).toBe("Search");

    vi.stubGlobal("fetch", async () => new Response('{"error":"bad_request","message":"no"}', { status: 400 }));
    await expect(change({ font_size: 40 })).rejects.toThrow("no");
    expect(ui.font_size).toBe(20);
  });

  it("switches the loopback API and its port as the API answers, the interface untouched", async () => {
    const before = { ...ui };
    let sent: unknown;
    vi.stubGlobal("fetch", async (_: string, init: RequestInit) => {
      sent = JSON.parse(String(init.body));
      return new Response(JSON.stringify({ loopback: { enabled: true, port: 28500 }, interface: before }), { status: 200 });
    });
    await serve({ enabled: true });
    expect(sent).toEqual({ loopback: { enabled: true } });
    expect({ ...loopback }).toEqual({ enabled: true, port: 28500 });
    expect({ ...ui }).toEqual(before);
  });

  it("shows the welcome until it is closed once, kept in user.db: hidden at once, saved, read back", async () => {
    const at = (welcomed: boolean) => ({ loopback: { ...loopback }, interface: { ...ui }, welcomed });
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(at(false)), { status: 200 }));
    await load();
    expect(welcome.seen).toBe(false);
    let sent: unknown;
    vi.stubGlobal("fetch", async (_: string, init: RequestInit) => {
      sent = JSON.parse(String(init.body));
      return new Response(JSON.stringify(at(true)), { status: 200 });
    });
    const closing = closeWelcome();
    expect(welcome.seen, "hidden before the API answers").toBe(true);
    await closing;
    expect(sent).toEqual({ welcomed: true });
    // the next start reads it back
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(at(true)), { status: 200 }));
    await load();
    expect(welcome.seen).toBe(true);
  });

  it("cycles the themes light, reading, dark and back, the button named by the next in both languages", () => {
    const seen: Theme[] = ["light"];
    for (let i = 0; i < 3; i++) seen.push(nextTheme(seen[i]));
    expect(seen).toEqual(["light", "reading", "dark", "light"]);
    expect(seen.slice(1).map((n) => strings.ar.theme[n])).toEqual(["وضع القراءة", "المظهر الداكن", "المظهر الفاتح"]);
    expect(seen.slice(1).map((n) => strings.en.theme[n])).toEqual(["Reading theme", "Dark theme", "Light theme"]);
  });

  it("takes a font size of 12 to 32 and a port of 1 to 65535, whole numbers only", () => {
    expect([11, 12, 32, 33, 20.5, NaN].map((n) => within(n, SIZE))).toEqual([false, true, true, false, false, false]);
    expect([0, 1, 65535, 65536].map((n) => within(n, PORT))).toEqual([false, true, true, false]);
  });

  it("says an answer that is not the API's own (a bare 500) in the interface's language, its status after it", () => {
    ui.language = "ar";
    const e = new ApiError(500, "http", "Internal Server Error");
    expect(t().settingsLoadError(reason(e))).toBe("تعذّر تحميل الإعدادات: أجاب التطبيق بخطأ (Internal Server Error)");
    ui.language = "en";
    expect(t().settingsLoadError(reason(e))).toBe("The settings could not be loaded: The app answered with an error (Internal Server Error)");
  });

  it("says no answer at all (the browser's \"Failed to fetch\") in the interface's language, without the browser's words", async () => {
    vi.stubGlobal("fetch", async () => {
      throw new TypeError("Failed to fetch");
    });
    const e = await load().catch((x: unknown) => x);
    expect(e).toBeInstanceOf(ApiError);
    ui.language = "ar";
    expect(t().settingsLoadError(reason(e))).toBe("تعذّر تحميل الإعدادات: لم يُجب التطبيق");
    ui.language = "en";
    expect(t().settingsLoadError(reason(e))).toBe("The settings could not be loaded: The app did not answer");
  });

  it("says a kept message in the interface's language of the moment, not the one it failed in", () => {
    ui.language = "ar";
    const e = new ApiError(500, "internal", "disk full");
    const said: Said = () => t().error(reason(e));
    expect(said()).toBe("خطأ: خطأ داخلي في التطبيق (disk full)");
    ui.language = "en";
    expect(said()).toBe("Error: An internal error of the app (disk full)");
  });
});
