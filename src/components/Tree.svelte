<script lang="ts">
  // The tree of an item, drawn as a fan: the open item is a glowing orb on the start side. A
  // root opens into its words on an arc (one call); a clicked word's dot grows into an orb half the root's, joined to
  // it, the other words fading out, its meanings and links as cards beside it (one call); the root's orb goes back; a card fans its references out on the arc; a reference opens its page
  // in a card beside the fan. A noun's or a particle's item shows its cards at once. A search that found the
  // item through a word of it opens the fan at that word; a noun's or particle's, its meanings marked.
  import { tick } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion, Tween } from "svelte/motion";
  import { draw, fade, scale } from "svelte/transition";
  import * as api from "../lib/api";
  import {
    type Arc,
    type Card,
    type Ref,
    cardRefs,
    cards,
    curve,
    edgeWidth,
    greyed,
    half,
    layout,
    marked,
    openable,
    opening,
    orbRadius,
    ordered,
    pageCardWidth,
    place,
    searched,
    SPAN,
    stageBox,
    wordKey,
  } from "../lib/tree";
  import { across, controls, rove } from "../lib/roving";
  import { lead, named, onLine } from "../lib/text";
  import { marks, openPanel, panel, toggleMark } from "../lib/panel.svelte";
  import { dir, reason, type Said, t, ui } from "../lib/ui.svelte";
  import CopyMeaning from "./CopyMeaning.svelte";
  import FanArc from "./FanArc.svelte";
  import Flag from "./Flag.svelte";
  import PageCard from "./PageCard.svelte";
  import RefButton from "./RefButton.svelte";

  interface Props {
    item: api.Item;
    /** a word to open at once, by UUID (a link's target); else the word the search found the item through */
    focus?: string;
    onopen: (target: api.Target) => void;
  }
  let { item, focus, onopen }: Props = $props();

  const uid = $props.id();
  // the component is keyed by the item (ItemCard): it is the same for the component's life
  const rowsOf = new Map<string, Promise<api.WordRows>>();
  let words = $state<api.Word[]>();
  let rootOpen = $state(false);
  /** the word that is the orb */
  let word = $state<api.Word>();
  let wordCards = $state<Card[]>([]);
  /** the card whose references are on the arc */
  let card = $state<Card>();
  /** the reference whose page is shown */
  let reading = $state<Ref>();
  let busy = $state("");
  let error = $state<Said>();
  /** the arcs' scroll: the item in the middle */
  let at = $state(0);
  let refAt = $state(0);
  /** false once the arc is scrolled: what comes in by scrolling was there all along, drawn at once */
  let motion = $state(true);

  const hit = $derived(searched(item));
  /** whether a word opens: a searched word always, alone if it has nothing; another if it is `openable` */
  const opens = (w: api.Word): boolean => openable(w) || hit(w);
  /** a noun's or particle's meanings of the row the search found it through */
  const through = $derived(item.has_words ? new Set<string>() : marked(item));
  const shownCards = $derived(word ? wordCards : item.has_words ? [] : cards(item));
  const refList = $derived(card ? cardRefs(card) : []);
  const fan = $derived<"words" | "refs" | undefined>(card ? "refs" : rootOpen && !word && words ? "words" : undefined);

  // the geometry, in pixels from the start side; it follows the font size and the stage's width: the orb a fifth
  // in from the start side, the arc in the middle, a page card on the far side (`pageCardWidth`), the fan then laid
  // out in what the card leaves it
  let vh = $state(window.innerHeight);
  let W = $state(1000);
  const f = $derived(ui.font_size);
  const step = $derived(f * 2);
  /** nothing fanned out: the stage is only the orb's, and grows to the fan's when the root opens */
  const shut = $derived(!rootOpen && !word && !shownCards.length);
  /** the height of the orb's name, counts and buttons (measured), its top 1.7 radii above the orb's centre */
  let label = $state(0);
  const opened = Tween.of(() => (shut ? 0 : 1), { duration: () => time(300), easing: cubicOut });
  /** the shut stage, as it was when the stage last shut: opening, it grows from there, whatever its label does then
   * (its «loading» line going), so it never shrinks on the way */
  let wasShut = { h: 0, y: 0 };
  const shutBox = $derived.by(() =>
    shut ? (wasShut = stageBox(vh, f, false, label - orbRadius(f) * 1.7)) : wasShut,
  );
  const box = $derived.by(() => {
    const [a, b] = [shutBox, stageBox(vh, f, true)];
    // where nothing moves (`time`), at once: the tween would read its duration a frame late
    const k = time(300) ? opened.current : Number(!shut);
    return { h: Math.round(a.h + (b.h - a.h) * k), y: a.y + (b.y - a.y) * k };
  });
  const H = $derived(box.h);
  /** the page card's width beside the fan; undefined: none, or under the fan (a stage too narrow for it) */
  const pageW = $derived(reading ? pageCardWidth(W, f) : undefined);
  /** the fan's width: the stage's, less the page card beside it and its margin */
  const fanW = $derived(pageW === undefined ? W : W - pageW - f);
  const lay = $derived(layout(fanW, f, !!word, !!reading));
  const orb = $derived({ x: lay.orb, y: box.y, r: orbRadius(f) });
  const R = $derived((H / 2 - step) / Math.sin(SPAN));
  /** the open word's orb, half the root's: it grows from the word's dot (`from`) as `grow` goes 0 to 1 */
  const wordOrb = $derived({ x: lay.word, y: orb.y, r: orb.r / 2 });
  let from = $state({ x: 0, y: 0 });
  const grow = new Tween(1, { duration: 0 });
  /** the other words, fading out as a word opens */
  let fading = $state(false);
  const grown = $derived({
    x: from.x + (wordOrb.x - from.x) * grow.current,
    y: from.y + (wordOrb.y - from.y) * grow.current,
    r: 2.2 + (wordOrb.r - 2.2) * grow.current,
  });
  /** where the cards' lines start: the open word's orb, or the item's */
  const source = $derived(word ? { x: wordOrb.x + wordOrb.r * 1.5, y: orb.y } : { x: orb.x + orb.r * 1.5, y: orb.y });
  const cardX = $derived(lay.cardX);
  const cardW = $derived(lay.card);
  /** a card's least height; one with a longer text is as tall as its text, whole (measured: `heights`) */
  const cardH = $derived(f * 5.6);
  let sizes = $state<ResizeObserverSize[][]>([]);
  const heights = $derived(sizes.map((s) => s?.[0]?.blockSize ?? 0));
  /** where the arc's items end: a font size before the page card, or the stage's end */
  const end = $derived(fanW - f);
  const gap = $derived(f * 0.7);
  /** each card's middle from the top of the cards' list, the list centred on the orb while it is shorter than the stage */
  const middles = $derived.by(() => {
    const h = shownCards.map((_, i) => heights[i] || cardH);
    const total = h.reduce((a, b) => a + b + gap, -gap);
    let y = Math.max(f, (H - total) / 2);
    return h.map((x) => ((y += x + gap), y - gap - x / 2));
  });
  const cardsTop = $derived(middles.length ? middles[0] - (heights[0] || cardH) / 2 : f);
  let cardScroll = $state(0);
  const cardY = (i: number) => (middles[i] ?? 0) - cardScroll;
  const chosen = $derived(card ? shownCards.findIndex((c) => c.key === card?.key) : -1);
  const wordsArc: Arc = $derived({ cx: Math.max(orb.x + orb.r * 4, fanW * 0.5) - R, cy: orb.y, r: R, step, at });
  const refsArc: Arc = $derived({ cx: lay.refs - R, cy: orb.y, r: R, step, at: refAt });
  const time = (ms: number) => (motion && !prefersReducedMotion.current ? ms : 0);

  let stage: HTMLElement;
  /** the stage and the page card: Escape and the arrows are heard from both */
  let view: HTMLElement;
  let orbButton: HTMLButtonElement | undefined = $state();

  async function focusOn(selector: string): Promise<void> {
    await tick();
    stage?.querySelector<HTMLElement>(selector)?.focus();
  }

  async function loadWords(): Promise<boolean> {
    if (words) return true;
    busy = "item";
    error = undefined;
    try {
      words = ordered((await api.itemWords(item.id)).words, hit);
      return true;
    } catch (e) {
      error = () => t().error(reason(e));
      return false;
    } finally {
      busy = "";
    }
  }

  // the root opened, its arc on the first of the searched words; none, at its start. Nothing scrolls:
  // the arc's middle is at the orb's height, and the item's heading stays in view
  async function toggleRoot(): Promise<void> {
    if (rootOpen) {
      rootOpen = false;
      return;
    }
    if (!(await loadWords()) || !words) return;
    at = Math.max(0, words.findIndex(hit));
    motion = true;
    rootOpen = true;
  }

  /** Opens word `w`, the `i`th of the arc, its orb taking the focus unless `keep` (a search's: the field keeps it). */
  async function openWord(w: api.Word, i: number, keep = false): Promise<void> {
    if (!opens(w)) return;
    busy = wordKey(w);
    error = undefined;
    try {
      if (!rowsOf.has(w.id)) rowsOf.set(w.id, api.word(w.id));
      const found = (await rowsOf.get(w.id)!).rows.find((r) => r.row === w.row);
      wordCards = found ? cards(found) : [];
    } catch (e) {
      rowsOf.delete(w.id);
      error = () => t().error(reason(e));
      return;
    } finally {
      busy = "";
    }
    // the word's dot where it is on the arc, then the arc's middle (where it comes back to)
    const dot = place(wordsArc, i);
    from = { x: dot.x, y: dot.y };
    at = i;
    cardScroll = 0;
    card = undefined;
    reading = undefined;
    motion = true;
    void grow.set(0, { duration: 0 });
    fading = true;
    setTimeout(() => (fading = false), time(300));
    word = w;
    void grow.set(1, { duration: time(450) });
    await tick();
    if (!keep) orbButton?.focus();
  }

  /** The page card closed (its × or Escape): the focus back on the reference that opened it, else on its card. */
  async function unread(): Promise<void> {
    const i = refList.findIndex((r) => r.key === reading?.key);
    reading = undefined;
    await tick();
    (
      stage?.querySelector<HTMLElement>(`.arc [data-index="${i}"] button.ref`) ??
      stage?.querySelector<HTMLElement>(".cards [aria-expanded='true']")
    )?.focus();
  }

  /** Back to the root's words, the word in the middle of the arc and focused. */
  async function back(): Promise<void> {
    word = undefined;
    card = undefined;
    reading = undefined;
    motion = true;
    await focusOn(`[data-index="${at}"] button.word`);
  }

  function choose(c: Card): void {
    reading = undefined;
    motion = true;
    if (card?.key === c.key) card = undefined;
    else {
      refAt = 0;
      card = c;
    }
  }

  // a link's target word: its root opened, then the word, shown with the item's heading
  async function reveal(id: string): Promise<void> {
    if (!(await loadWords()) || !words) return;
    const i = words.findIndex((w) => w.id === id);
    if (i < 0) return;
    at = i;
    rootOpen = true;
    if (openable(words[i])) await openWord(words[i], i);
    await tick();
    stage?.closest("article")?.scrollIntoView({ block: "start" });
  }

  // the word the search found the item through, opened as if clicked, its first card's references on the arc:
  // its meanings, else its synonyms and relations, else its pages (`cards`), else the word alone; the focus stays in the
  // search field, and the page where it is
  async function found(m: api.MatchedWord): Promise<void> {
    // the word asked for beside the root's words, not after them; its failure is said when it is opened
    if (!rowsOf.has(m.id)) {
      const rows = api.word(m.id);
      rows.catch(() => undefined);
      rowsOf.set(m.id, rows);
    }
    if (!(await loadWords()) || !words) return;
    const i = words.findIndex((w) => w.id === m.id && w.row === m.row);
    if (i < 0) return;
    at = i;
    rootOpen = true;
    await openWord(words[i], i, true);
    if (wordCards[0]) choose(wordCards[0]);
  }

  // a root opens on a click, or at once to show a link's target or the searched word
  const start = (): void => {
    const m = opening(item);
    if (focus) void reveal(focus);
    else if (m && item.has_words) void found(m);
  };
  start();

  /** Moves the arc's middle by `d` items. */
  function scroll(d: number, to?: number): void {
    const n = fan === "words" ? (words?.length ?? 0) : refList.length;
    const next = Math.min(Math.max(0, to ?? (fan === "words" ? at : refAt) + d), Math.max(0, n - 1));
    motion = false;
    if (fan === "words") at = next;
    else refAt = next;
  }

  // the wheel turns the arc (not a scrollable card list or page under the pointer); the keys too, and Escape goes back
  // one step: the page card, the card, the word, the root
  $effect(() => {
    const wheel = (e: WheelEvent) => {
      if (!fan || (e.target as Element).closest(".cards, .page-card")) return;
      e.preventDefault();
      scroll((e.deltaY * (e.deltaMode === 1 ? step : 1)) / step);
    };
    const keys = (e: KeyboardEvent) => {
      const row = (e.target as Element).closest<HTMLElement>(".arc [data-index]");
      if (e.key === "Escape") {
        e.preventDefault();
        if (reading) void unread();
        else if (card) {
          stage.querySelector<HTMLElement>(".cards [aria-expanded='true']")?.focus();
          card = undefined;
        } else if (word) void back();
        else if (rootOpen) {
          rootOpen = false;
          void focusOn(".root");
        }
        return;
      }
      if (!fan || !row) return;
      const i = Number(row.dataset.index);
      const a = fan === "words" ? wordsArc : refsArc;
      const to = { ArrowDown: i + 1, ArrowUp: i - 1, PageDown: i + half(a), PageUp: i - half(a), Home: 0, End: 1e9 }[
        e.key
      ];
      if (to === undefined) return;
      e.preventDefault();
      scroll(0, to);
      void focusOn(`.arc [data-index="${fan === "words" ? at : refAt}"] button:enabled`);
    };
    stage.addEventListener("wheel", wheel, { passive: false });
    view.addEventListener("keydown", keys);
    return () => {
      stage.removeEventListener("wheel", wheel);
      view.removeEventListener("keydown", keys);
    };
  });

  // the cards are one Tab stop too (as the arc: lib/roving): the focused card, else the open one, else the first; the
  // arrows up and down, Home and End move along them, the arrows across walk a card's own controls
  let cardList: HTMLElement | undefined = $state();
  let cardKept = $state(-1);
  const cardAt = $derived(cardKept >= 0 ? cardKept : Math.max(chosen, 0));
  $effect(() => {
    void shownCards;
    const at = cardAt;
    rove(cardList?.querySelectorAll<HTMLElement>(":scope > li") ?? [], (row) => Number(row.dataset.card) === at);
  });
  // a noun or particle found through a row of it: its first marked meaning brought into the cards' view, once,
  // when the cards are measured
  const firstMarked = $derived(shownCards.findIndex((c) => c.type === "meaning" && through.has(c.branch.head)));
  let markedShown = false;
  $effect(() => {
    if (markedShown || !cardList || firstMarked < 0 || !heights[firstMarked]) return;
    markedShown = true;
    const li = cardList.querySelector<HTMLElement>(`[data-card="${firstMarked}"]`);
    if (li && li.offsetTop + li.offsetHeight > cardList.scrollTop + cardList.clientHeight)
      cardList.scrollTop = li.offsetTop - (cardList.clientHeight - li.offsetHeight) / 2;
  });

  function cardKeys(e: KeyboardEvent): void {
    across(e, "[data-card]");
    const i = Number((e.target as Element).closest<HTMLElement>("[data-card]")?.dataset.card ?? -1);
    const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: shownCards.length - 1 }[e.key];
    if (i < 0 || to === undefined) return;
    e.preventDefault();
    const row = cardList?.querySelector(`[data-card="${Math.min(Math.max(to, 0), shownCards.length - 1)}"]`);
    if (row) controls(row)[0]?.focus();
  }

  /** An item focused off the arc (by Tab) comes to its middle. */
  function focused(i: number): void {
    const a = fan === "words" ? wordsArc : refsArc;
    if (Math.abs(i - a.at) > half(a) * 0.7) scroll(0, i);
  }

  // the nodes shown translated in the preferred translation language: one call for the item and the words
  // of its open root (an open word among them), again when they (a string: an unchanged list asks nothing), the language or a translation change; the last
  // call wins, and its error is the marks' own, gone with the next call or no language
  let translated = $state(new Set<string>());
  let marksError = $state<Said>();
  let asked = 0;
  const shown = $derived(
    [item.id, ...(rootOpen && words ? words.map((w) => w.id) : [])].join(" "),
  );
  $effect(() => {
    const ids = shown.split(" ");
    const lang = ui.translation_language;
    void panel.changed;
    const mine = ++asked;
    marksError = undefined;
    if (!lang) {
      translated = new Set();
      return;
    }
    api.translated(ids).then(
      (r) => mine === asked && (translated = new Set(r.translated)),
      (e) => mine === asked && (marksError = () => t().error(reason(e))),
    );
  });

  const rtl = $derived(dir(ui.language) === "rtl");
  /** a word's name: its form, searched or not, its meaning count (as shown) */
  const wordName = (w: api.Word): string => named(w.form, hit(w) && t().searched, t().count.meanings(w.meanings));
</script>

<!-- every item and word takes translations ("+", the side panel) and a bookmark -->
{#snippet actions(kind: api.NodeKind, id: string, label: string)}
  <button
    type="button"
    class="act"
    aria-label={t().translationsOfNode(kind, label)}
    onclick={() => openPanel({ kind: "translations", node: { kind, id, label } })}>+</button
  >
  <!-- filled when bookmarked; a press bookmarks it, or removes its bookmark -->
  <button
    type="button"
    class="act"
    class:marked={marks.ids.has(id)}
    aria-label={t().bookmark(kind, label)}
    aria-pressed={marks.ids.has(id)}
    onclick={() => toggleMark({ kind, id })}>{marks.ids.has(id) ? "★" : "☆"}</button
  >
  {#if translated.has(id)}
    <span class="translated" title={t().translatedIn(ui.translation_language)}
      >✓ <bdi lang={ui.translation_language}>{ui.translation_language}</bdi></span
    >
  {/if}
{/snippet}

<!-- an interface count, its number set large ("2 مؤلف") -->
{#snippet stat(text: string)}
  {@const [n, label] = lead(text)}{#if n}<b>{n}</b>{/if}{onLine(label)}
{/snippet}

{#snippet wordRow(i: number)}
  {@const w = words![i]}
  <button
    type="button"
    class="node word"
    class:grey={greyed(w)}
    class:hit={hit(w)}
    disabled={!opens(w)}
    aria-expanded={opens(w) ? false : undefined}
    aria-label={wordName(w)}
    onclick={() => openWord(w, i)}
  >
    <span class="ar" dir="rtl" lang="ar">{onLine(w.form)}</span>
    {#if hit(w)}<bdi class="searched">{t().searched}</bdi>{/if}
    <bdi class="count">{onLine(t().count.meanings(w.meanings))}</bdi>
  </button>
  {#if w.misprint}
    <Flag correct={w.correct} />
  {/if}
  {@render actions("word", w.id, w.form)}
  {#if busy === wordKey(w)}<span class="count">{t().loading}</span>{/if}
{/snippet}

{#snippet refRow(i: number)}
  {@const r = refList[i]}
  {#if r.cite}<bdi class="count">{t().cite}</bdi>{/if}
  <span class="ar quote" dir="rtl" lang="ar" title={r.text}>«{onLine(r.text)}»</span>
  {#if r.quote.misprint}
    <Flag correct={r.quote.correct} />
  {/if}
  <RefButton
    book={r.quote.book}
    pageId={r.quote.page_id}
    volume={r.quote.volume}
    page={r.quote.page}
    onpick={() => (reading = r)}
  />
{/snippet}

<svelte:window bind:innerHeight={vh} />

<div class="tree" aria-busy={busy !== ""}>
  <div class="view" bind:this={view} style:--page-w={pageW === undefined ? undefined : `${pageW}px`}
    style:--fan-half="{H / 2}px">
    <div
      class="stage"
      bind:this={stage}
      bind:clientWidth={W}
      style:height="{H}px"
      style:--orb-at="{rtl ? W - orb.x : orb.x}px"
    >
      <svg class="fan" aria-hidden="true">
        <defs>
          <radialGradient id="{uid}-halo">
            <stop offset="0" style:stop-color="var(--orb-2)" stop-opacity="0.5" />
            <stop offset="0.45" style:stop-color="var(--ray)" stop-opacity="0.12" />
            <stop offset="1" style:stop-color="var(--ray)" stop-opacity="0" />
          </radialGradient>
          <radialGradient id="{uid}-core" cx="0.38" cy="0.32" r="0.75">
            <stop offset="0" style:stop-color="var(--orb)" />
            <stop offset="0.5" style:stop-color="var(--orb-2)" />
            <stop offset="1" style:stop-color="var(--orb-2)" stop-opacity="0.35" />
          </radialGradient>
          <linearGradient id="{uid}-ray" gradientUnits="userSpaceOnUse" x1={source.x} x2={cardX}>
            <stop offset="0" style:stop-color="var(--ray)" stop-opacity="0.15" />
            <stop offset="1" style:stop-color="var(--ray)" stop-opacity="0.85" />
          </linearGradient>
        </defs>
        <!-- an orb: a glowing core in fine turning rings, over a halo and a faint disc -->
        {#snippet sphere(x: number, y: number, r: number)}
          <circle class="disc" cx={x} cy={y} r={r * 3.3} />
          <circle cx={x} cy={y} r={r * 2.6} fill="url(#{uid}-halo)" />
          <circle class="ring" cx={x} cy={y} r={r * 1.5} />
          <circle class="ring fine" cx={x} cy={y} r={r * 1.3} />
          <circle class="ring fine back" cx={x} cy={y} r={r * 1.65} />
          <circle class="core" cx={x} cy={y} r={r * 0.85} fill="url(#{uid}-core)" />
          <ellipse class="shine" cx={x - r * 0.28} cy={y - r * 0.36} rx={r * 0.32} ry={r * 0.18} />
        {/snippet}
        <g style:transform-origin="{orb.x}px {orb.y}px" in:scale={{ duration: time(450), start: 0.3 }}>
          {@render sphere(orb.x, orb.y, orb.r)}
        </g>
        {#if word}
          {@const d = curve(orb.x + orb.r * 1.5, orb.y, grown.x - grown.r * 1.5, grown.y)}
          <!-- the word's orb, still joined to the root's -->
          <g>
            <path class="under" {d} stroke-width="5" />
            <path class="line" {d} stroke="var(--ray)" stroke-opacity="0.7" stroke-width="1.5" />
            {@render sphere(grown.x, grown.y, grown.r)}
          </g>
        {/if}
        {#each shownCards as c, i (c.key)}
          {@const d = curve(source.x, source.y, cardX, cardY(i))}
          <g class:on={chosen === i}>
            <path class="under" {d} stroke-width={edgeWidth(c) * 3 + 3} in:fade={{ duration: time(500) }} />
            <path
              class="line"
              {d}
              stroke="url(#{uid}-ray)"
              stroke-width={edgeWidth(c)}
              in:draw={{ duration: time(500), delay: time(Math.min(i * 40, 300) + (word ? 350 : 0)) }}
            />
            <g in:fade={{ duration: time(200), delay: time(Math.min(i * 40, 300) + (word ? 750 : 400)) }}>
              <circle class="tip" cx={cardX} cy={cardY(i)} r="7" />
              <circle class="dot" cx={cardX} cy={cardY(i)} r="2.5" />
            </g>
          </g>
        {/each}
      </svg>

      <div
        class="row orb"
        bind:offsetHeight={label}
        style:inset-inline-start="{orb.x - f * (word ? 4.25 : 6)}px"
        style:inset-block-start="{orb.y - orb.r * 1.7}px"
        style:width="{f * (word ? 8.5 : 12)}px"
      >
        {#if item.has_words}
          <!-- the root's orb: it opens its words, and goes back to them from an open word -->
          <button
            type="button"
            class="node root"
            aria-expanded={rootOpen}
            aria-label={named(item.display, t().counts(item.counts, true))}
            style:padding-block-start="{orb.r * 3.6}px"
            onclick={() => (word ? back() : toggleRoot())}
          >
            <span class="ar" dir="rtl" lang="ar">{onLine(item.display)}</span>
            <bdi class="count">{onLine(t().counts(item.counts, true))}</bdi>
          </button>
        {:else}
          <span class="node root" style:padding-block-start="{orb.r * 3.6}px"
            ><span class="ar" dir="rtl" lang="ar">{onLine(item.display)}</span></span
          >
        {/if}
        <span class="actions">{@render actions("item", item.id, item.display)}</span>
        {#if busy !== "" && !busy.startsWith("w:")}<span class="count">{t().loading}</span>{/if}
      </div>

      {#if word}
        <div
          class="row orb small"
          style:inset-inline-start="{wordOrb.x - f * 4}px"
          style:inset-block-start="{orb.y - wordOrb.r * 1.7}px"
          style:width="{f * 8}px"
          in:fade={{ duration: time(250), delay: time(300) }}
        >
          <button
            type="button"
            class="node word"
            class:grey={greyed(word)}
            class:hit={hit(word)}
            aria-expanded="true"
            aria-label={wordName(word)}
            style:padding-block-start="{wordOrb.r * 3.6}px"
            bind:this={orbButton}
            onclick={back}
          >
            <span class="ar" dir="rtl" lang="ar">{onLine(word.form)}</span>
            {#if hit(word)}<bdi class="searched">{t().searched}</bdi>{/if}
            <bdi class="count">{onLine(t().count.meanings(word.meanings))}</bdi>
          </button>
          {#if !wordCards.length && !busy}
            <!-- a searched word with no meaning, no link and no page: alone, saying so -->
            <p class="none">{t().noMeaning}</p>
          {/if}
          {#if word.misprint}
            <Flag correct={word.correct} />
          {/if}
          <span class="actions">{@render actions("word", word.id, word.form)}</span>
        </div>
      {/if}

      {#if (fan === "words" || fading) && words}
        <!-- the other words fade out as a word opens -->
        <div class:gone={word} inert={!!word}>
          <FanArc
          arc={wordsArc}
          n={words.length}
          from={{ x: orb.x + orb.r * 1.5, y: orb.y }}
          {end}
          label={t().wordsOf(item.display)}
          key={(i) => wordKey(words![i])}
          dim={(i) => greyed(words![i])}
          {motion}
          onfocus={focused}
          row={wordRow}
        />
        </div>
      {/if}

      {#if shownCards.length}
        {#key word ? wordKey(word) : "item"}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions: the arrows, for the buttons in it -->
          <ol
            class="cards"
            bind:this={cardList}
            onkeydown={cardKeys}
            onfocusin={(e) => (cardKept = Number((e.target as Element).closest<HTMLElement>("[data-card]")?.dataset.card ?? -1))}
            onfocusout={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && (cardKept = -1)}
            aria-label={t().cardsOf(word?.form ?? item.display)}
            style:inset-inline-start="{cardX}px"
            style:width="{cardW + f * 3}px"
            style:padding-block-start="{cardsTop}px"
            onscroll={(e) => (cardScroll = e.currentTarget.scrollTop)}
          >
            {#each shownCards as c, i (c.key)}
              <li
                class="row card"
                data-card={i}
                style:min-height="{cardH}px"
                style:width="{cardW}px"
                bind:borderBoxSize={sizes[i]}
                style:margin-block-end="{gap}px"
                in:fade={{ duration: time(300), delay: time(Math.min(i * 40, 300) + 200) }}
              >
                {#if c.type === "meaning"}
                  <!-- a noun's or particle's meaning the search found it through, marked -->
                  <button
                    type="button"
                    class="node meaning"
                    class:hit={through.has(c.branch.head)}
                    aria-expanded={chosen === i}
                    onclick={() => choose(c)}
                    aria-label={named(
                      c.branch.head,
                      through.has(c.branch.head) && t().ofSearched,
                      t().count.authors(c.branch.weight),
                    )}
                    title={c.branch.head}
                  >
                    <span class="ar head" dir="rtl" lang="ar">{onLine(c.branch.head)}</span>
                    <bdi class="stat">{@render stat(t().count.authors(c.branch.weight))}</bdi>
                  </button>
                  <span class="extras"><CopyMeaning meaning={c.branch} /></span>
                {:else if c.type === "found"}
                  <!-- a word with no meaning: the places where the db finds it, counted as places, not pages -->
                  <button type="button" class="node link" aria-expanded={chosen === i} onclick={() => choose(c)}>
                    <span class="head">{t().found}</span>
                    <bdi class="stat">{@render stat(t().count.places(c.found.length))}</bdi>
                  </button>
                {:else}
                  <button
                    type="button"
                    class="node link"
                    aria-expanded={chosen === i}
                    aria-label={named(c.link.head)}
                    onclick={() => choose(c)}
                  >
                    <span class="ar head" dir="rtl" lang="ar">{onLine(c.link.head)}</span>
                  </button>
                  <span class="extras">
                    {#if t().links[c.link.kind]}
                      <span class="tag" class:synonym={c.link.kind === "synonym"}>{t().links[c.link.kind]}</span>
                    {/if}
                    {#if c.link.misprint}
                      <Flag correct={c.link.correct} />
                    {/if}
                    {#if c.link.target}
                      {@const target = c.link.target}
                      <button type="button" class="go" onclick={() => onopen(target)}>{t().open}</button>
                    {/if}
                  </span>
                {/if}
              </li>
            {/each}
          </ol>
        {/key}
      {/if}

      {#if card && chosen >= 0}
        {#key card.key}
          <FanArc
            arc={refsArc}
            n={refList.length}
            from={{ x: cardX + cardW, y: cardY(chosen) }}
            label={t().refsOf(card.type === "meaning" ? card.branch.head : card.type === "link" ? card.link.head : (word?.form ?? ""))}
            key={(i) => refList[i].key}
            width={() => (card ? edgeWidth(card) : 1.2)}
            {end}
            {motion}
            onfocus={focused}
            row={refRow}
          />
        {/key}
      {/if}
    </div>
    <!-- beside the fan, or under it: the same card, moved and not drawn again when the stage's width changes -->
    {#if reading}
      {#key reading.key}
        <PageCard quote={reading.quote} at={reading.at} below={pageW === undefined} onclose={unread} />
      {/key}
    {/if}
  </div>
  {#if error}<p class="error" role="alert">{error()}</p>{/if}
  {#if marksError}<p class="error" role="alert">{marksError()}</p>{/if}
</div>

<style>
  .tree {
    margin-block: 0.5em 1em;
  }
  .view {
    position: relative;
  }
  .stage {
    position: relative;
    overflow: hidden;
    border-radius: 1.5em;
    background: var(--stage);
  }
  .disc {
    fill: var(--ray);
    fill-opacity: 0.025;
    stroke: var(--ray);
    stroke-opacity: 0.1;
  }
  .ring {
    fill: none;
    stroke: var(--ray);
    stroke-opacity: 0.25;
    stroke-width: 0.75;
  }
  /* fine rings of particles around the orb, turning slowly */
  .fine {
    stroke: var(--orb-2);
    stroke-opacity: 0.8;
    stroke-width: 3;
    stroke-dasharray: 0.6 3.4;
    stroke-linecap: round;
    transform-box: fill-box;
    transform-origin: center;
    animation: turn 60s linear infinite;
  }
  .fine.back {
    stroke: var(--ray);
    stroke-opacity: 0.35;
    stroke-width: 1.5;
    stroke-dasharray: 0.5 7;
    animation-direction: reverse;
  }
  @keyframes turn {
    to {
      transform: rotate(1turn);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fine {
      animation: none;
    }
  }
  .core {
    filter: drop-shadow(0 0 10px var(--orb-2));
  }
  .shine {
    fill: #fff;
    opacity: 0.55;
    filter: blur(2px);
  }
  .orb {
    position: absolute;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 0.4em;
  }
  .orb .node {
    border: none;
    box-shadow: none;
    background: none;
    flex-direction: column;
    align-items: center;
    gap: 0.35em;
    max-width: 100%;
    white-space: normal;
  }
  .orb .ar {
    font-size: 1.5em;
    font-weight: bold;
    line-height: 1.3;
  }
  .gone {
    opacity: 0;
    transition: opacity 0.3s;
    pointer-events: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .gone {
      transition: none;
    }
  }
  .orb.small .ar {
    font-size: 1.2em;
  }
  /* the counts on one line under the orb, wider than the orb's column if they must */
  .orb .count {
    white-space: nowrap;
    padding: 0.15em 0.7em;
    border: 1px solid var(--edge);
    border-radius: 1em;
    background: var(--surface);
  }
  .actions {
    display: flex;
    gap: 0.3em;
    align-items: center;
    opacity: 0.55;
    transition: opacity 0.2s;
  }
  .orb:hover .actions,
  .orb:focus-within .actions,
  :global(.arc .row:hover) .actions,
  :global(.arc .row:focus-within) .actions {
    opacity: 1;
  }
  .node {
    font: inherit;
    border: 1px solid var(--edge);
    border-radius: 1em;
    background: var(--surface);
    color: inherit;
    padding: 0.05em 0.7em;
    display: inline-flex;
    gap: 0.6em;
    align-items: baseline;
    cursor: pointer;
  }
  /* a word on the arc: its text first, its count a small chip */
  :global(.arc) .word {
    border-color: transparent;
    border-radius: 0.8em;
    background: none;
    padding-inline: 0.3em;
    font-size: 1.05em;
  }
  :global(.arc) .word:hover:enabled {
    color: var(--glow);
  }
  :global(.arc) .word .count {
    padding: 0 0.5em;
    border-radius: 0.6em;
    background: var(--surface);
    border: 1px solid var(--edge);
  }
  .grey {
    color: var(--grey);
  }
  .grey:disabled {
    cursor: default;
  }
  /* a searched word: warm, ringed; its text at 4.5:1 on the ground */
  :global(.arc) .hit,
  .hit {
    color: var(--branch);
    border: 2px solid var(--glow-soft);
    text-shadow: 0 0 0.8em var(--glow-soft);
  }
  .orb .hit {
    border: none;
  }
  .node:focus-visible {
    outline: 2px solid var(--glow);
    outline-offset: 2px;
  }
  .cards {
    position: absolute;
    inset-block: 0;
    margin: 0;
    padding-inline: 0;
    padding-block-end: 1em;
    list-style: none;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .card {
    position: relative;
    display: flex;
  }
  .extras {
    position: absolute;
    inset-block-end: 0.5em;
    inset-inline-end: 0.7em;
    display: flex;
    gap: 0.3em;
    align-items: center;
  }
  /* a card: glass, its text first, its weight a numeral */
  .card .node {
    flex: 1;
    min-width: 0;
    flex-direction: column;
    justify-content: center;
    align-items: start;
    gap: 0.15em;
    padding: 0.3em 0.9em;
    border-radius: 0.9em;
    text-align: start;
    background: linear-gradient(160deg, var(--surface-2), var(--surface));
    box-shadow: var(--shadow);
    transition:
      border-color 0.2s,
      box-shadow 0.2s;
  }
  .card .node:hover {
    border-color: var(--glow-soft);
  }
  .card .node[aria-expanded="true"] {
    border-color: var(--glow);
    box-shadow:
      0 0 0 1px var(--glow-soft),
      0 0 1.6em -0.2em var(--glow-soft),
      var(--shadow);
  }
  /* a card's text whole, however long: the card grows with it */
  .head {
    line-height: 1.8;
    padding-block-start: 0.25em;
    font-size: 1em;
  }
  /* room under a link's text for its tag and its "open" (the extras, at the card's foot) */
  .card .link {
    padding-block-end: 1.9em;
  }
  .stat {
    font-size: 0.75em;
    color: var(--muted);
  }
  .stat :global(b) {
    font-size: 1.45em;
    color: var(--fg);
    margin-inline-end: 0.25em;
  }
  .marked {
    color: var(--glow);
  }
  .searched,
  .translated {
    font-size: 0.75em;
    color: var(--branch);
  }
  .count {
    font-size: 0.75em;
    color: var(--muted);
  }
  .none {
    margin: 0.3em 0 0;
    font-size: 0.75em;
    color: var(--muted);
    text-align: center;
  }
  .tag {
    font-size: 0.8em;
    color: var(--branch);
    background: var(--tag);
    border-radius: 0.6em;
    padding: 0 0.5em;
  }
  .tag.synonym {
    background: none;
    color: var(--muted);
  }
  /* a reference on the arc, where room is short: its quote gives way first, then its book's title (whole in its name),
     its volume and page always whole */
  :global(.arc button.ref) {
    display: inline-flex;
    gap: 0.3em;
    min-width: 0;
  }
  :global(.arc button.ref bdi:first-child) {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  :global(.arc button.ref bdi:last-child) {
    flex-shrink: 0;
  }
  .quote {
    flex-shrink: 100;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 18em;
    font-size: 1.05em;
  }
  .go {
    font: inherit;
    font-size: 0.75em;
    border: 1px solid var(--glow);
    border-radius: 1em;
    background: none;
    color: var(--branch);
    cursor: pointer;
    padding: 0 0.6em;
  }
</style>
