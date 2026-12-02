// The only way to the data: one typed function per `/v1` route the screens use, the shapes of the
// OpenAPI description at `/docs`. In the app the calls go through the `sibawayh://` scheme (src-tauri/src/lib.rs); in
// a browser (dev, Playwright) to `/v1` on the page's own origin, which Vite passes to the loopback API
// (vite.config.ts). The API records every call for the trail itself.
import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";

export interface BookRef {
  name: string;
  title: string;
  author: string;
}
export interface Quote {
  book: BookRef;
  page_id: number;
  end_page: number;
  volume?: string | null;
  page?: string | null;
  text: string;
  start_b: number;
  end_b: number;
  misprint: boolean;
  correct?: string | null;
}
export interface Reference {
  quote: Quote;
  cites: Quote[];
}
/** A meaning: one branch, with all its references. */
export interface Branch {
  head: string;
  weight: number;
  references: Reference[];
}
export type LinkKind = "synonym" | "plural" | "singular" | "masdar" | "feminine" | "diminutive" | "other";
export type Target = { kind: "word"; id: string } | { kind: "item"; id: string };
export interface LinkReference {
  of: string;
  text: string;
  quote: Quote;
}
export interface Link {
  kind: LinkKind;
  head: string;
  misprint: boolean;
  correct?: string | null;
  target?: Target | null;
  references: LinkReference[];
}
export type Kind = "root" | "noun" | "particle" | "unused" | "held";
export interface Counts {
  words: number;
  meanings: number;
  books: number;
}
/** A weak variant with its proof: the item's entries where the books write it so, and its books. */
export interface Variant {
  spelling: string;
  books: string[];
  sources: BookRef[];
  entries: Entry[];
}
/** A matched form listed under two items or more: one proof per item, each naming it. */
export interface Exception {
  form: string;
  root: string;
  root_id: string;
  book: BookRef;
  page_id: number;
  volume?: string | null;
  page?: string | null;
  /** none where the proof cites a gharib book of books.db */
  quote: string | null;
  /** the quote's place on its page (as a `Quote`'s), its form's where it has no quote: all three none where the
   * page does not have it */
  end_page: number | null;
  start_b: number | null;
  end_b: number | null;
}
export interface Entry {
  book: BookRef;
  heading: string;
  page_id: number;
  last_page: number;
  volume?: string | null;
  page?: string | null;
}
/** A row of the searched word under an item, with its own meanings; the lookup gives them in
 * the order the search opens them, the first the one that opens (7). */
export interface MatchedWord {
  id: string;
  /** its place among the rows sharing its UUID: the `row` of its word in `GET /v1/items/{id}/words` */
  row: number;
  form: string;
  vowelled: boolean;
  misprint: boolean;
  correct?: string | null;
  meanings: Branch[];
}
export interface Item {
  id: string;
  kind: Kind;
  display: string;
  counts: Counts;
  root_meanings: Branch[];
  meanings: Branch[];
  matched_words: MatchedWord[];
  links: Link[];
  entries: Entry[];
  variants: Variant[];
  exception: boolean;
  exceptions: Exception[];
  forms: string[];
  has_words: boolean;
  /** the query is the item's name typed bare: the item shown at its centre, no word opened */
  named: boolean;
  held?: string | null;
  note?: string | null;
}
export type Stage = "lexicon" | "books" | "not_found" | "too_short";
export interface BookPages {
  book: string;
  title: string;
  pages: number;
}
export interface Lookup {
  query: string;
  folded: string;
  /** the word the lexicon has when it has none as typed: the query without its attached particles, its items
   * found as if it had been typed; null when found as typed, or not at all */
  found_as: string | null;
  stage: Stage;
  items: Item[];
  books: BookPages[];
}
/** A word of a root's words branch: a derivative row. */
export interface Word {
  id: string;
  /** its place among the rows sharing its UUID: the `row` of its row in `GET /v1/words/{id}` */
  row: number;
  form: string;
  meanings: number;
  /** its synonyms and relations, as its row shows them in `GET /v1/words/{id}` */
  links: number;
  /** the places where the db finds its row (its attestations), several of them on a page at times */
  attestations: number;
  misprint: boolean;
  correct?: string | null;
}
export interface Words {
  item: string;
  words: Word[];
}
export interface WordRow {
  row: number;
  form: string;
  vowelled: boolean;
  misprint: boolean;
  correct?: string | null;
  meanings: Branch[];
  links: Link[];
  attestations: Attestation[];
}
/** A place where the db finds a word's row (lexicon.db `attestations`). */
export interface Attestation {
  book: BookRef;
  page_id: number;
  volume?: string | null;
  page?: string | null;
  form: string;
  span?: Span | null;
}
export interface WordRows {
  id: string;
  item: { id: string; kind: Kind; display: string };
  rows: WordRow[];
}
export interface Span {
  start_b: number;
  end_b: number;
}
export interface BookPage {
  book: BookRef;
  page_id: number;
  volume: string;
  page: string;
  text: string;
  footnotes: string;
  prev?: number | null;
  next?: number | null;
  highlight?: Span | null;
}
/** A book of the library and the page it opens at. */
export interface LibraryBook {
  book: BookRef;
  /** `books.kind` as books.db stores it: the library's groups */
  kind: string;
  /** one of the lexicon's 27 books (the others: the 11 of kind `quran-hadith`) */
  lexicon: boolean;
  first_page?: number | null;
  /** its author's year of death, Hijri, as books.db holds it; null where it holds none */
  death?: number | null;
}
/** A quote's place, to highlight it on each of its pages (`GET /v1/books/{book}/pages/{page}`). */
export interface QuotePlace {
  quote_page: number;
  start_b: number;
  end_page: number;
  end_b: number;
}
export interface Hit {
  page_id: number;
  volume: string;
  page: string;
  before: string;
  text: string;
  after: string;
  span: Span;
}
export interface BookHits {
  book: BookRef;
  query: string;
  folded: string;
  hits: Hit[];
  offset: number;
  limit: number;
  pages: number;
}
export type Step = "decompress" | "indexes" | "search" | "ids";
export interface Status {
  version: string;
  state: "building" | "ready" | "failed";
  progress?: { step: Step; done: number; total: number } | null;
  error?: string | null;
}
/** A db and its sha256 (data/SOURCE.md). */
export interface DbHash {
  name: string;
  sha256: string;
}
/** What the user saw, to report a problem: the last calls, oldest first. */
export interface Trail {
  version: string;
  dbs: DbHash[];
  calls: string[];
}

export interface HistoryEntry {
  query: string;
  at: string;
}
export type Language = "ar" | "en";
export type Font = "Amiri" | "Scheherazade New" | "Lateef" | "Harmattan" | "KacstNaskh";
/** The themes: light, the warm reading one, dark. */
export type Theme = "light" | "reading" | "dark";
export interface Interface {
  language: Language;
  font: Font;
  font_size: number;
  theme: Theme;
  view: "simple" | "advanced";
  /** the preferred translation language: a language code, empty when none is set */
  translation_language: string;
}
/** The loopback server's setting: off by default, on a port the user can change. */
export interface Loopback {
  enabled: boolean;
  port: number;
}
export interface Settings {
  interface: Interface;
  loopback: Loopback;
  /** the welcome closed once: never shown again */
  welcomed: boolean;
}
/** An item or a word, by its UUID. */
export type NodeKind = "item" | "word";
/** A translation; `found` false when the lexicon no longer has its node, `label` naming it then. */
export interface Translation {
  target: string;
  kind: NodeKind;
  label: string;
  lang: string;
  text: string;
  found: boolean;
}
export type Mark = { kind: NodeKind; id: string } | { kind: "page"; book: string; page: number };
/** A page's book, printed volume and page, as books.db has them. */
export interface PagePlace {
  book: BookRef;
  volume: string;
  page: string;
}
export interface Bookmark {
  mark: Mark;
  label?: string | null;
  /** a page's place; none for an item or a word, or a page books.db does not have */
  place?: PagePlace | null;
  at: string;
  found: boolean;
}
/** The parts of user.db an export or an import takes: `translations` is `all` or languages. */
export interface Parts {
  translations?: string | null;
  bookmarks?: boolean;
  history?: boolean;
  settings?: boolean;
}
export interface Tally {
  added: number;
  skipped: number;
}
/** A part of user.db an export file holds. */
export type Part = "translations" | "bookmarks" | "history" | "settings";
export type ImportReport = Partial<Record<Part, Tally | null>>;

const object = (v: unknown): v is Record<string, unknown> => v !== null && typeof v === "object" && !Array.isArray(v);

/** The parts a file chosen to import holds, each in its form (`UserData`): a list, the settings an object. A value
 * that is no such file ({}, [], null, a part of another form) holds none. */
export function partsHeld(file: unknown): Record<Part, boolean> {
  const f = object(file) ? file : {};
  return {
    translations: Array.isArray(f.translations),
    bookmarks: Array.isArray(f.bookmarks),
    history: Array.isArray(f.history),
    settings: object(f.settings),
  };
}

/** Whether a file chosen to import is an export of this app: its `format` the one the export writes (`UserData`); a
 * file made by hand without it the API refuses. */
export const exported = (file: unknown): boolean => object(file) && file.format === "sibawayh-user-data";

/** An answer other than 2xx: the API's `{error, message}`. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

let base = "";

/** Where the API is: the scheme's origin in the app (`sibawayh://localhost`, `http://sibawayh.localhost` on Windows),
 * the page's own origin in a browser. */
export function apiBase(): string {
  return isTauri() ? convertFileSrc("", "sibawayh").replace(/\/$/, "") : "";
}

/** Sets the API's origin (tests). */
export function setBase(origin: string): void {
  base = origin;
}

type Query = Record<string, string | number | boolean | null | undefined>;

/** A query's values encoded, the unset values left out. */
function search(query: Query): string {
  const q = new URLSearchParams();
  for (const [k, v] of Object.entries(query)) if (v !== null && v !== undefined) q.set(k, String(v));
  return q.toString();
}

/** The URL of a route: the path's parts and the query's values encoded, the unset values left out. */
export function url(path: string, query: Query = {}): string {
  const s = search(query);
  return `${base}${path}${s ? `?${s}` : ""}`;
}

async function call<T>(target: string, init?: RequestInit): Promise<T> {
  // no answer at all (the browser's own words, as "Failed to fetch"): `unreachable`
  const r = await fetch(target, init).catch((e: unknown) => {
    throw new ApiError(0, "unreachable", e instanceof Error ? e.message : String(e));
  });
  if (!r.ok) {
    const body = await r.json().catch(() => ({ error: "http", message: r.statusText }));
    throw new ApiError(r.status, body.error ?? "http", body.message ?? r.statusText);
  }
  return (await r.json()) as T;
}

const get = <T>(path: string, query?: Query) => call<T>(url(path, query));
const post = <T>(path: string, body: unknown, query?: Query) =>
  call<T>(url(path, query), {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
const seg = encodeURIComponent;

export const status = () => get<Status>("/v1/status");
export const trail = () => get<Trail>("/v1/trail");
export const lookup = (q: string) => get<Lookup>("/v1/lookup", { q });
export const item = (id: string) => get<Item>(`/v1/items/${seg(id)}`);
export const itemWords = (id: string) => get<Words>(`/v1/items/${seg(id)}/words`);
export const word = (id: string) => get<WordRows>(`/v1/words/${seg(id)}`);
export const library = () => get<LibraryBook[]>("/v1/books");
export const page = (book: string, pageId: number, at?: QuotePlace) =>
  get<BookPage>(`/v1/books/${seg(book)}/pages/${pageId}`, { ...at });
export const hits = (book: string, q: string, offset = 0, limit = 20) =>
  get<BookHits>(`/v1/books/${seg(book)}/hits`, { q, offset, limit });
export const addHistory = (query: string) => post<HistoryEntry>("/v1/history", { query });
export const history = () => get<HistoryEntry[]>("/v1/history");
export const clearHistory = () => post<unknown>("/v1/history/clear", {});

export const settings = () => get<Settings>("/v1/settings");
export const setSettings = (change: { interface?: Partial<Interface>; loopback?: Partial<Loopback>; welcomed?: true }) =>
  post<Settings>("/v1/settings", change);

export const translations = (target?: string) => get<Translation[]>("/v1/translations", { target });
/** Which of the nodes shown are translated in the preferred translation language: none when it is unset. */
export const translated = (ids: string[]) =>
  post<{ lang: string; translated: string[] }>("/v1/translations/translated", { ids });
export const addTranslation = (target: string, lang: string, text: string) =>
  post<Translation>("/v1/translations", { target, lang, text });

export const bookmarks = () => get<Bookmark[]>("/v1/bookmarks");
export const addBookmark = (mark: Mark) => post<Bookmark>("/v1/bookmarks", mark);
export const deleteBookmark = (mark: Mark) => post<Bookmark>("/v1/bookmarks/delete", mark);

const partsQuery = (p: Parts): Query => ({
  translations: p.translations ?? undefined,
  bookmarks: p.bookmarks || undefined,
  history: p.history || undefined,
  settings: p.settings || undefined,
});
export const exportData = (parts: Parts) => get<unknown>("/v1/export", partsQuery(parts));
/** In the app's window, where a page's download may do nothing: the shell asks where to save with the system's save
 * dialog and writes `GET /v1/export`'s file there (src-tauri/src/export.rs). The path it was saved to, or null
 * when the user cancelled; a failure is the API's `{error, message}`, or `not_saved`. */
export async function saveExport(parts: Parts): Promise<string | null> {
  try {
    return await invoke<string | null>("export_user_data", { query: search(partsQuery(parts)) });
  } catch (e) {
    const body = (e ?? {}) as { error?: string; message?: string };
    throw new ApiError(0, body.error ?? "internal", body.message ?? String(e));
  }
}
/** Whether the page is in the app's window (Tauri) rather than a browser. */
export const inApp = (): boolean => isTauri();
export const importData = (parts: Parts, file: unknown) => post<ImportReport>("/v1/import", file, partsQuery(parts));
