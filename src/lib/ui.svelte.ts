// The interface's state: the settings (language, Arabic font, font size, theme, view), kept in user.db through
// `/v1/settings` and applied on start from it; a change is shown as the API answers it.
import * as api from "./api";
import { ar, type Strings } from "./i18n/ar";
import { en } from "./i18n/en";

export type Lang = api.Language;
export const strings: Record<Lang, Strings> = { ar, en };

/** The bundled naskh fonts, as the settings take them; their files come with src/fonts.ts. */
export const FONTS: readonly api.Font[] = ["Amiri", "Scheherazade New", "Lateef", "Harmattan", "KacstNaskh"];
/** The font size's bounds, in CSS pixels. */
export const SIZE = { min: 12, max: 32 } as const;

/** The themes in the order the top bar's button cycles them. */
export const THEMES: readonly api.Theme[] = ["light", "reading", "dark"];
/** The theme the top bar's button switches to from `theme`: the next one, the last back to the first. */
export const nextTheme = (theme: api.Theme): api.Theme => THEMES[(THEMES.indexOf(theme) + 1) % THEMES.length];

/** The settings shown until `GET /v1/settings` answers: the defaults. */
export const ui = $state<api.Interface>({
  language: "ar",
  font: "Amiri",
  font_size: 18,
  theme: "light",
  view: "advanced",
  translation_language: "",
});

/** The loopback server's setting, shown in the settings: off by default, on its default port. */
export const loopback = $state<api.Loopback>({ enabled: false, port: 28461 });
/** A port the loopback server can take. */
export const PORT = { min: 1, max: 65535 } as const;

/** Whether the reader has closed the welcome once: unknown until `GET /v1/settings` answers. */
export const welcome = $state<{ seen?: boolean }>({});

/** Shows the settings as the API holds them. */
export function apply(s: api.Settings): void {
  Object.assign(ui, s.interface);
  Object.assign(loopback, s.loopback);
  welcome.seen = s.welcomed;
}

/** Loads the settings at start. */
export const load = async (): Promise<void> => apply(await api.settings());

/** Changes some settings in user.db, then shows them as the API answers. */
export const change = async (c: Partial<api.Interface>): Promise<void> =>
  apply(await api.setSettings({ interface: c }));

/** Changes the loopback server (it starts, stops or moves at once), then shows it as the API answers. */
export const serve = async (c: Partial<api.Loopback>): Promise<void> => apply(await api.setSettings({ loopback: c }));

/** The welcome closed: hidden at once, and never shown again once user.db keeps it. */
export async function closeWelcome(): Promise<void> {
  welcome.seen = true;
  apply(await api.setSettings({ welcomed: true }));
}

/** A whole number within `range`, from a number field: what a setting takes. */
export const within = (n: number, range: { min: number; max: number }): boolean =>
  Number.isInteger(n) && n >= range.min && n <= range.max;

/** The interface's strings, in its language. */
export const t = (): Strings => strings[ui.language];

/** The interface's direction: Arabic right-to-left, English left-to-right. */
export const dir = (lang: Lang): "rtl" | "ltr" => (lang === "ar" ? "rtl" : "ltr");

/** A message kept as how to say it, not as the words said: shown in the interface's language of the moment, so a
 * change of language says it again (no field keeps the old one). */
export type Said = (() => string) | undefined;

/** What went wrong, in the interface's language: the API's error code as a sentence, with the API's own message after
 * it (as the trail has it, for a report); a file that is not JSON, said as such. */
export function reason(e: unknown): string {
  if (e instanceof api.ApiError) {
    const said = t().errors[e.code];
    // no answer: the browser's words are not the reader's language, and tell nothing more
    if (e.code === "unreachable") return said;
    return said ? `${said} (${e.message})` : e.message;
  }
  if (e instanceof SyntaxError) return t().notJson;
  return e instanceof Error ? e.message : String(e);
}
