// The window's title follows the interface's language: set through Tauri in the app, nothing in
// a browser.
import { afterEach, describe, expect, it, vi } from "vitest";

const tauri = vi.hoisted(() => ({ inApp: false, setTitle: vi.fn(async (_: string) => {}) }));
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => tauri.inApp }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ setTitle: tauri.setTitle }) }));

import { ar } from "./i18n/ar";
import { en } from "./i18n/en";
import { windowTitle } from "./window";

afterEach(() => {
  tauri.setTitle.mockClear();
});

describe("windowTitle", () => {
  it("names the app's window in each interface's language", () => {
    tauri.inApp = true;
    windowTitle(ar.app);
    windowTitle(en.app);
    expect(tauri.setTitle.mock.calls).toEqual([
      ["موسوعة سيبويه للعربية الفصحى"],
      ["The Sibawayh Encyclopedia of Classical Arabic"],
    ]);
  });

  it("does nothing outside the app (a browser, Playwright)", () => {
    tauri.inApp = false;
    windowTitle(en.app);
    expect(tauri.setTitle).not.toHaveBeenCalled();
  });

  it("a refusal is no unhandled error", async () => {
    tauri.inApp = true;
    tauri.setTitle.mockRejectedValueOnce(new Error("not allowed"));
    expect(() => windowTitle(ar.app)).not.toThrow();
    await Promise.resolve();
  });
});
