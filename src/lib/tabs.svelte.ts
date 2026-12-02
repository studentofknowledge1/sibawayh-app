// The tabs: the lexicon's, always first and never closed, and a tab per book page opened from a
// reference. Tabs stay mounted; only the active one shows.
import type { QuotePlace } from "./api";

export interface PageTab {
  id: number;
  book: string;
  title: string;
  /** the page a reference opened it at, and its quote's place there (the last reference to show it) */
  page: number;
  at?: QuotePlace;
  /** how many times a reference has shown the tab again: each time, its page opens again with that reference's quote
   * highlighted in view */
  opened: number;
  /** the page shown (the book turned from `page`), its volume and printed page for the tab's name, and the book's
   * author, telling apart books of one title (the three غريب الحديث), once the page has come */
  shown?: { id: number; volume: string; page: string; author: string };
}

export const LEXICON = 0;
/** The library's tab: one, opened by the top bar's button, closed like a page's. */
export const LIBRARY = -1;

export const tabs = $state({
  pages: [] as PageTab[],
  library: false,
  active: LEXICON,
  next: 1,
});

/** Shows the library in its tab, opening it if it is not open. */
export function openLibrary(): void {
  tabs.library = true;
  tabs.active = LIBRARY;
}

/** Closes the library's tab; when it was shown, the lexicon's shows. */
export function closeLibrary(): void {
  tabs.library = false;
  if (tabs.active === LIBRARY) tabs.active = LEXICON;
}

/** Opens a book page in a new tab and shows it; the lookup stays in its own tab. A tab showing that page already is
 * shown instead, opened again on it with this reference's quote, or none, whatever quote it had. */
export function openPage(book: string, title: string, page: number, at?: QuotePlace): number {
  const open = tabs.pages.find((p) => p.book === book && (p.shown?.id ?? p.page) === page);
  if (open) {
    Object.assign(open, { page, at, opened: open.opened + 1 });
    tabs.active = open.id;
    return open.id;
  }
  const id = tabs.next++;
  tabs.pages.push({ id, book, title, page, at, opened: 0 });
  tabs.active = id;
  return id;
}

/** Closes a page's tab; when it was the one shown, its neighbour (or the lexicon's) shows. */
export function closePage(id: number): void {
  const i = tabs.pages.findIndex((p) => p.id === id);
  if (i < 0) return;
  tabs.pages.splice(i, 1);
  if (tabs.active === id) tabs.active = (tabs.pages[i] ?? tabs.pages[i - 1])?.id ?? LEXICON;
}

/** Closes every book page's tab and the library's, each as its own close button would; the lexicon's stays. */
export function closeAll(): void {
  for (const p of [...tabs.pages]) closePage(p.id);
  closeLibrary();
}

/** Names a tab after the book, volume and page it shows, as the book is turned (a page opened from a bookmark knows
 * only its book's stable name until then). */
export function showing(id: number, title: string, shown: NonNullable<PageTab["shown"]>): void {
  const tab = tabs.pages.find((p) => p.id === id);
  if (tab) Object.assign(tab, { title, shown });
}

/** A tab's name: its book's title, and its author when another open tab shows another book of that title. */
export function tabName(tab: PageTab): string {
  const twin = tabs.pages.some((p) => p.book !== tab.book && p.title === tab.title);
  return twin && tab.shown ? `${tab.title} — ${tab.shown.author}` : tab.title;
}
