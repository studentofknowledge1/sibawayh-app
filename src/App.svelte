<script lang="ts">
  // The window: the search (the whole word, then Enter; a virtual Arabic keyboard on demand),
  // the settings applied, the first run's progress and welcome, the tabs (the lexicon's,
  // then the book pages opened from it), and the side panel (src/lib/panel.svelte.ts).
  import { tick } from "svelte";
  import * as api from "./lib/api";
  import { loadMarks, openPanel, panel, type Panel } from "./lib/panel.svelte";
  import { closeAll, closeLibrary, closePage, LEXICON, LIBRARY, openLibrary, tabName, tabs } from "./lib/tabs.svelte";
  import { named, onLine } from "./lib/text";
  import { change, closeWelcome, dir, load, nextTheme, reason, type Said, t, ui, welcome } from "./lib/ui.svelte";
  import { windowTitle } from "./lib/window";
  import BookPage from "./components/BookPage.svelte";
  import BooksStage from "./components/BooksStage.svelte";
  import Copied from "./components/Copied.svelte";
  import ItemCard from "./components/ItemCard.svelte";
  import Keyboard from "./components/Keyboard.svelte";
  import Library from "./components/Library.svelte";
  import Popover from "./components/Popover.svelte";
  import SidePanel from "./components/SidePanel.svelte";
  import Welcome from "./components/Welcome.svelte";

  let status = $state<api.Status>();
  let typed = $state("");
  let box: HTMLInputElement | undefined = $state();
  let keyboard = $state(false);
  /** a lookup's answer, or an item opened by its UUID (a link's target, a bookmark, a translation) */
  let result = $state<{ lookup?: api.Lookup; items: api.Item[]; focus?: { item: string; word?: string } }>();
  let error = $state<Said>();
  let statusError = $state<Said>();
  let historyError = $state<Said>();
  let settingsError = $state<Said>();
  let searches = 0;

  const message = (e: unknown): Said => () => t().error(reason(e));

  // the settings, as user.db keeps them, applied on start; until they come, the defaults
  async function settings(action: () => Promise<void>, failed = t().settingsError): Promise<void> {
    try {
      await action();
      settingsError = undefined;
    } catch (e) {
      settingsError = () => failed(reason(e));
    }
  }
  // a failed load is said as such, in the interface's language of the moment
  void settings(load, (m) => t().settingsLoadError(m));

  // the tree's bookmark stars, again whenever user.db changes
  $effect(() => {
    void panel.changed;
    void loadMarks();
  });

  // on <html>: the interface's language and direction, the Arabic font, the font size, the theme and the view
  // (the view changes nothing yet, both views showing everything)
  $effect(() => {
    const html = document.documentElement;
    html.lang = ui.language;
    html.dir = dir(ui.language);
    html.style.setProperty("--arabic", `"${ui.font}"`);
    html.style.fontSize = `${ui.font_size}px`;
    html.dataset.theme = ui.theme;
    html.dataset.view = ui.view;
    document.title = t().app;
    windowTitle(t().app);
  });

  // the first-run build: the search waits for the data
  async function poll(): Promise<void> {
    // a failed check shows until the next one answers
    try {
      status = await api.status();
      statusError = undefined;
    } catch (e) {
      statusError = message(e);
    }
    if (status?.state !== "ready" && status?.state !== "failed") setTimeout(poll, 500);
  }
  void poll();

  async function show(q: string): Promise<void> {
    // the last search wins: an earlier answer, or failure, arriving late is dropped
    const mine = ++searches;
    error = undefined;
    historyError = undefined;
    panel.notice = undefined;
    result = undefined;
    tabs.active = LEXICON;
    let lookup: api.Lookup;
    try {
      lookup = await api.lookup(q);
    } catch (e) {
      if (mine === searches) error = message(e);
      return;
    }
    if (mine !== searches) return;
    result = { lookup, items: lookup.items };
    // every lookup goes into the history; a failed save is said apart, the lookup still shown
    try {
      await api.addHistory(lookup.query);
      panel.changed++;
    } catch (e) {
      if (mine === searches) historyError = () => t().historyError(reason(e));
    }
  }

  /** the two-roots proofs of every item found: a written word's flag names all the roots of its vowellings, those its
   * item does not list included */
  const proofs = $derived(result?.items.flatMap((i) => i.exceptions) ?? []);

  /** an answer is open: an item shown in the lexicon's tab, which the skip button after the field reaches */
  const answered = $derived(!!result?.items.length && tabs.active === LEXICON);
  /** Where the skip button takes the focus, the first found in the first item: its opened word, else the meaning
   * its search marked, else its root's orb, else a noun's or particle's cards (their Tab stop), else its first
   * control (an unused root's reference). Tab keeps the page's order (WCAG 2.4.3). */
  const ANSWER = [
    ".tree .orb.small button.word",
    ".tree .cards button.hit",
    ".tree button.root",
    ".tree .cards button[tabindex='0']",
    "button:enabled",
  ];
  function toAnswer(): void {
    const item = document.querySelector("#answer article.item");
    for (const at of ANSWER) {
      const to = item?.querySelector<HTMLElement>(at);
      if (to) {
        to.focus();
        return;
      }
    }
  }

  function submit(ev: SubmitEvent): void {
    ev.preventDefault();
    if (typed.trim()) void show(typed);
  }

  // a node by its UUID: a link's target, a bookmark, a translation. An item is opened as the API gives it
  // (`GET /v1/items/{id}`); a word, in its item's tree, opened there.
  async function open(target: api.Target): Promise<void> {
    const mine = ++searches;
    error = undefined;
    historyError = undefined;
    panel.notice = undefined;
    tabs.active = LEXICON;
    try {
      const id = target.kind === "word" ? (await api.word(target.id)).item.id : target.id;
      const item = await api.item(id);
      if (mine !== searches) return;
      typed = item.display;
      result = { items: [item], focus: { item: item.id, word: target.kind === "word" ? target.id : undefined } };
    } catch (e) {
      if (mine === searches) error = message(e);
    }
  }

  const PANELS: Panel["kind"][] = ["settings", "history", "bookmarks", "translations", "data", "report"];
  /** the menu's button: a panel opened from the menu gives the focus back to it */
  let gearButton = $state<HTMLButtonElement>();

  // the lexicon's tab: from another tab, shows the lookup kept there; clicked when shown, returns
  // to the start: the field and the answer cleared, a lookup still on its way dropped, the book tabs and the library's
  // closed, the field ready to type in
  function home(): void {
    if (tabs.active !== LEXICON) {
      tabs.active = LEXICON;
      return;
    }
    closeAll();
    searches++;
    typed = "";
    result = undefined;
    error = undefined;
    historyError = undefined;
    box?.focus();
  }

  // a tab closed: the focus goes to the tab shown in its place
  async function closeTab(close: () => void): Promise<void> {
    close();
    await tick();
    document.querySelector<HTMLElement>(".tabs [role=tab][aria-selected=true]")?.focus();
  }

  /** the theme the top bar's button switches to: the next in its cycle */
  const next = $derived(nextTheme(ui.theme));

  const ready = $derived(status?.state === "ready");

  /** the welcome: shown until the reader closes it once, user.db keeping that; not while the
   * settings are unknown */
  const welcoming = $derived(welcome.seen === false);

  // the build over and the welcome closed, the search field is ready to type in
  $effect(() => {
    if (ready && !welcoming) box?.focus();
  });

  // the virtual keyboard types where the cursor is, replacing a selection, and the field keeps the focus
  async function edit(change: (at: number, end: number) => { text: string; caret: number }): Promise<void> {
    const at = box?.selectionStart ?? typed.length;
    const end = box?.selectionEnd ?? at;
    const next = change(at, end);
    typed = next.text;
    await tick();
    box?.focus();
    box?.setSelectionRange(next.caret, next.caret);
  }
  const type = (k: string) =>
    edit((at, end) => ({ text: typed.slice(0, at) + k + typed.slice(end), caret: at + k.length }));
  const erase = () =>
    edit((at, end) => {
      const from = at === end ? Math.max(0, at - 1) : at;
      return { text: typed.slice(0, from) + typed.slice(end), caret: from };
    });
  // Escape closes the virtual keyboard, and only that: from the field or a key, the field keeps its text and
  // takes the focus; from elsewhere, the focus stays where it is. Taken first (capture), and marked as handled: the side
  // panel's own Escape leaves it
  function escape(e: KeyboardEvent): void {
    if (e.key !== "Escape" || !keyboard) return;
    keyboard = false;
    e.preventDefault();
    const at = e.target as HTMLElement;
    if (at === box || at.closest?.(".keyboard")) box?.focus();
  }
</script>

<svelte:window onkeydowncapture={escape} />

{#snippet gear()}
  <svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round">
    <circle cx="12" cy="12" r="3" />
    <path
      d="M12 2.8l1.6 2.3 2.7-.8.6 2.7 2.7.6-.8 2.7 2.3 1.7-2.3 1.6.8 2.7-2.7.6-.6 2.7-2.7-.8L12 21.2l-1.6-2.4-2.7.8-.6-2.7-2.7-.6.8-2.7L2.8 12l2.4-1.7-.8-2.7 2.7-.6.6-2.7 2.7.8z"
    />
  </svg>
{/snippet}

<header class="bar glass">
  <form role="search" onsubmit={submit}>
    <input
      type="search"
      aria-label={t().searchLabel}
      placeholder={t().placeholder}
      dir="rtl"
      lang="ar"
      autocomplete="off"
      spellcheck="false"
      bind:value={typed}
      bind:this={box}
      disabled={!ready}
    />
    <!-- a button, not a link: WebKit on macOS leaves links out of Tab by default -->
    {#if answered}<button type="button" class="skip pill" onclick={toAnswer}>{t().toWord}</button>{/if}
    <button
      type="button"
      class="pill glyph"
      aria-label={t().keyboard}
      title={t().keyboard}
      aria-expanded={keyboard}
      disabled={!ready}
      onclick={() => (keyboard = !keyboard)}>⌨</button
    >
    <button type="submit" class="pill primary" disabled={!ready}>{t().search}</button>
  </form>
  <nav>
    <!-- the library, then the menu folding the panels and the language, then the theme -->
    <button
      type="button"
      class="pill icon"
      aria-label={t().library}
      title={t().library}
      aria-pressed={tabs.library && tabs.active === LIBRARY}
      onclick={openLibrary}
    >
      <!-- books on a shelf -->
      <svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round">
        <rect x="3" y="4" width="4" height="16" rx="0.8" />
        <rect x="8" y="6" width="4" height="14" rx="0.8" />
        <path d="M13.2 7.4l3.7-1.2 4 13-3.7 1.2z" />
        <path d="M3 9h4M8 10h4" />
      </svg>
    </button>
    <Popover label={t().menu} icon={gear} bind:button={gearButton}>
      {#snippet children(close)}
        <ul class="menu" aria-label={t().menu}>
          {#each PANELS as kind (kind)}
            <li>
              <button
                type="button"
                aria-pressed={panel.open?.kind === kind}
                onclick={() => {
                  openPanel({ kind }, gearButton);
                  close();
                }}>{t()[kind]}</button
              >
            </li>
          {/each}
          <li class="sep">
            <button
              type="button"
              lang={ui.language === "ar" ? "en" : "ar"}
              dir={ui.language === "ar" ? "ltr" : "rtl"}
              aria-label={t().languageLabel}
              onclick={() => {
                close(true);
                settings(() => change({ language: ui.language === "ar" ? "en" : "ar" }));
              }}>{t().language}</button
            >
          </li>
        </ul>
      {/snippet}
    </Popover>
    <!-- the theme: one button cycling the themes, named and drawn by the theme it switches to; the reading
         theme an open book, drawn as the bar's icons are (a font's book is a colour emoji) -->
    <button
      type="button"
      class="pill theme"
      aria-label={t().theme[next]}
      title={t().theme[next]}
      onclick={() => settings(() => change({ theme: next }))}
      >{#if next === "reading"}<svg
          viewBox="0 0 24 24"
          aria-hidden="true"
          fill="none"
          stroke="currentColor"
          stroke-width="1.6"
          stroke-linejoin="round"
          ><path d="M12 6.8C10.2 5.4 7.4 4.8 3.5 5.2v13.2c3.9-.4 6.7.2 8.5 1.6 1.8-1.4 4.6-2 8.5-1.6V5.2c-3.9-.4-6.7.2-8.5 1.6zM12 6.8V20" /></svg
        >{:else}{next === "dark" ? "☾" : "☀"}{/if}</button
    >
  </nav>
</header>
{#if keyboard && ready}<Keyboard ontype={type} ondelete={erase} />{/if}
{#if settingsError}<p class="error bar-note" role="alert">{settingsError()}</p>{/if}
{#if panel.notice}
  <p class="bar-note" class:error={"error" in panel.notice} role="status">
    {"key" in panel.notice ? t()[panel.notice.key] : t().error(reason(panel.notice.error))}
  </p>
{/if}
<Copied />

<div class="layout">
<div class="content">

<div class="tabs" role="tablist">
  <button type="button" class="pill" role="tab" aria-selected={tabs.active === LEXICON} onclick={home}
    >{t().lexicon}</button
  >
  {#if tabs.library}
    <span class="pill tab" class:on={tabs.active === LIBRARY}>
      <button type="button" role="tab" aria-selected={tabs.active === LIBRARY} onclick={() => (tabs.active = LIBRARY)}
        >{t().library}</button
      >
      <button type="button" class="close" aria-label={t().close} onclick={() => closeTab(closeLibrary)}>×</button>
    </span>
  {/if}
  {#each tabs.pages as p (p.id)}
    <span class="pill tab" class:on={tabs.active === p.id}>
      <button
        type="button"
        role="tab"
        aria-selected={tabs.active === p.id}
        aria-label={named(tabName(p), p.shown && t().page(p.shown.volume, p.shown.page))}
        onclick={() => (tabs.active = p.id)}
      >
        <bdi dir="rtl" lang="ar">{onLine(tabName(p))}</bdi>
        {#if p.shown}<bdi>{t().page(p.shown.volume, p.shown.page)}</bdi>{/if}
      </button>
      <button type="button" class="close" aria-label={t().close} onclick={() => closeTab(() => closePage(p.id))}>×</button>
    </span>
  {/each}
</div>

<main>
  <section id="answer" role="tabpanel" hidden={tabs.active !== LEXICON} aria-live="polite">
    {#if welcoming}<Welcome onclose={() => settings(closeWelcome)} />{/if}
    {#if status?.state === "building"}
      <p class="quiet">
        {t().preparing}{#if status.progress}{@const p = status.progress}: {t().steps[p.step]}
          ({t().number(p.done)}/{t().number(p.total)}){/if}
      </p>
      {#if status.progress}
        <progress
          aria-label={t().steps[status.progress.step]}
          max={status.progress.total}
          value={status.progress.done}
        ></progress>
      {/if}
    {:else if status?.state === "failed"}
      <p class="error" role="alert">{t().failed}: {status.error}</p>
    {/if}
    {#if statusError}<p class="error" role="alert">{statusError()}</p>{/if}
    {#if error}<p class="error" role="alert">{error()}</p>{/if}
    {#if historyError}<p class="error" role="alert">{historyError()}</p>{/if}
    {#if result}
      {@const l = result.lookup}
      {#key result}
        {#if !l || l.stage === "lexicon"}
          <!-- the word typed is not in the lexicon, the word without its attached particles is: said first -->
          {#if l?.found_as}<p class="result">{t().foundAs(l.query, l.found_as)}</p>{/if}
          {#each result.items as item (item.id)}
            <ItemCard {item} {proofs} focus={result.focus?.item === item.id ? result.focus.word : undefined} onopen={open} />
          {/each}
        {:else if l.stage === "books"}
          <BooksStage lookup={l} />
        {:else if l.stage === "too_short"}
          <p class="result quiet">{t().tooShort}</p>
        {:else}
          <p class="result quiet">{t().notFound(l.query)}</p>
        {/if}
      {/key}
    {/if}
  </section>
  {#if tabs.library}
    <section role="tabpanel" hidden={tabs.active !== LIBRARY}>
      <Library />
    </section>
  {/if}
  {#each tabs.pages as p (p.id)}
    <section role="tabpanel" hidden={tabs.active !== p.id}>
      <BookPage tab={p} />
    </section>
  {/each}
</main>
</div>
{#if panel.open}
  {#key panel.open}
    <SidePanel shown={panel.open} onopen={open} onsearch={(q) => ((typed = q), void show(q))} />
  {/key}
{/if}
</div>

<style>
  /* the top bar: glass, its controls pills (src/styles.css) */
  .bar {
    /* above what follows it: the menus folding open from it cover the panel and the keyboard */
    position: relative;
    z-index: 10;
    display: flex;
    flex-wrap: wrap;
    gap: 0.8em 1.2em;
    align-items: center;
    padding: 0.7em 1.2em;
    border-width: 0 0 1px;
    box-shadow: none;
  }
  form {
    position: relative;
    display: flex;
    gap: 0.5em;
    flex: 1;
    min-inline-size: min(100%, 20em);
  }
  /* the skip button to the answer: out of sight until it has the focus, then a pill under the field's start */
  .skip {
    position: absolute;
    inset-block-start: calc(100% + 0.4em);
    inset-inline-start: 0.6em;
    z-index: 1;
    color: var(--branch);
    background: var(--bg);
    white-space: nowrap;
  }
  .skip:not(:focus) {
    clip-path: inset(50%);
    inline-size: 1px;
    block-size: 1px;
    padding: 0;
    border: 0;
    overflow: hidden;
  }
  input {
    flex: 1;
    min-inline-size: 0;
    font-size: 1.3em;
    padding: 0.25em 1em;
    border-radius: 1em;
  }
  nav {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4em;
  }
  /* the menu's entries: a column of plain buttons, the chosen panel lit */
  .menu {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .menu button {
    display: block;
    inline-size: 100%;
    font: inherit;
    color: inherit;
    text-align: start;
    background: none;
    border: none;
    border-radius: 0.6em;
    padding: 0.4em 0.8em;
    cursor: pointer;
  }
  .menu button:hover,
  .menu button:focus-visible,
  .menu button[aria-pressed="true"] {
    background: var(--tag);
  }
  .menu button[aria-pressed="true"] {
    color: var(--branch);
  }
  .sep {
    border-block-start: 1px solid var(--line);
    margin-block-start: 0.3em;
    padding-block-start: 0.3em;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4em;
    padding: 0.7em 1.2em 0;
  }
  /* a book's tab: one pill, its title and its close */
  .tab {
    display: inline-flex;
    align-items: baseline;
    gap: 0.4em;
    padding-inline-end: 0.5em;
  }
  .tab button {
    border: none;
    background: none;
    cursor: pointer;
    padding: 0;
  }
  .tab.on {
    border-color: var(--glow);
    color: var(--branch);
    background: var(--tag);
    box-shadow: 0 0 1em -0.3em var(--glow-soft);
  }
  .close {
    color: var(--muted);
  }
  main {
    padding: 0 1.2em 2em;
  }
  .bar-note {
    margin: 0.4em 1.2em 0;
  }
  .layout {
    display: flex;
    align-items: flex-start;
  }
  .content {
    flex: 1;
    min-width: 0;
  }
  /* the keyboard's glyph, drawn small in the system font: as large as the field's text, the pill's height kept */
  /* the library's icon, the menu's size (Popover) */
  .icon {
    display: inline-flex;
    align-items: center;
    padding-inline: 0.55em;
  }
  .icon svg {
    width: 1.25em;
    height: 1.25em;
  }
  /* the theme's book: set in the line as the sun and the moon are, the button as tall */
  .theme svg {
    width: 1.2em;
    height: 1.2em;
    vertical-align: -0.25em;
  }
  .glyph {
    font-size: 1.9em;
    line-height: 0.9;
    padding-block: 0;
    padding-inline: 0.45em;
  }
</style>
