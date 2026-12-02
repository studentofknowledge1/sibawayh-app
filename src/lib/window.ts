// The app's window: its title, the app's name in the interface's language. Only in the app: a
// browser (dev, Playwright) has no Tauri window, its tab named by `document.title` alone.
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** Names the window `title` (the capability `core:window:allow-set-title`); nothing outside the app. A refusal leaves
 * the title it had: the window still bears the app's name, in Arabic (tauri.conf.json). */
export function windowTitle(title: string): void {
  if (isTauri()) getCurrentWindow().setTitle(title).catch(() => undefined);
}
