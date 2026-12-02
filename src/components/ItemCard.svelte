<script lang="ts">
  // An item at the centre: its name with its notes as badges beside it (a flag per matched
  // written word listed under two roots or more, naming its letters and its roots; its other spellings), a badge's
  // proof shown under the title on a click; its own meaning, its counts; an unused root with its reference, and a noun
  // or particle with no meaning and no link with its entries (لا); then the item's tree, where its words show.
  import type { Exception, Item, Target } from "../lib/api";
  import { flagsOf, placeOf, unpaged } from "../lib/notes";
  import { lead, named, onLine } from "../lib/text";
  import { t } from "../lib/ui.svelte";
  import Meaning from "./Meaning.svelte";
  import RefButton from "./RefButton.svelte";
  import Tree from "./Tree.svelte";

  interface Props {
    item: Item;
    /** the two-roots proofs of every item the lookup found: a vowelling of the item's word that it does not list is
     * listed by the others, its roots the word's too */
    proofs: Exception[];
    focus?: string;
    onopen: (t: Target) => void;
  }
  let { item, proofs, focus, onopen }: Props = $props();

  /** a note: a written word's flag, by its place among the item's flags, or the item's other spellings */
  type Note = number | "spellings";
  const uid = $props.id();
  const flags = $derived(flagsOf(item.exceptions, proofs));
  /** the badge whose proof is shown: a second click, or Escape, hides it, the focus back on its badge */
  let shown = $state<Note>();
  const badges: Partial<Record<Note, HTMLButtonElement>> = $state({});
  /** names as a badge joins them (روح وريح; روح and ريح), for its accessible name */
  const joined = (names: string[]): string => names.map((n, i) => (i ? t().and(names.length, i) : "") + n).join("");

  function escape(e: KeyboardEvent): void {
    if (e.key !== "Escape" || shown === undefined) return;
    e.preventDefault();
    e.stopPropagation();
    badges[shown]?.focus();
    shown = undefined;
  }
</script>

{#snippet badge(note: Note, label: string, names: string[], word?: string)}
  <button
    type="button"
    class="pill badge"
    class:spellings={word === undefined}
    aria-label={named(word, `${label}:`, joined(names))}
    aria-expanded={shown === note}
    aria-controls="{uid}-{note}"
    bind:this={badges[note]}
    onclick={() => (shown = shown === note ? undefined : note)}
    >{#if word !== undefined}<span class="sign" aria-hidden="true">⚑</span><bdi class="word" dir="rtl" lang="ar"
        >{onLine(word)}</bdi
      >{" "}{/if}{label}:
    {#each names as name, i (i)}{#if i}{t().and(names.length, i)}{/if}<bdi class="name" dir="rtl" lang="ar"
        >{onLine(name)}</bdi
      >{/each}</button
  >
{/snippet}

<article class="item" aria-label={item.display}>
  <!-- svelte-ignore a11y_no_static_element_interactions: Escape, for the badges and the proof's buttons in it -->
  <div class="identity" onkeydown={escape}>
    <header>
      <h2><span dir="rtl" lang="ar">{onLine(item.display)}</span></h2>
      <span class="chip">{t().kinds[item.kind]}</span>
      <!-- a flag per written word, naming its letters and all its roots, never another word's -->
      {#each flags as flag, f (flag.word)}
        {@render badge(f, t().exception(flag.roots.length), flag.roots.map((r) => r.name), flag.word)}
      {/each}
      {#if item.variants.length}
        {@render badge("spellings", t().variants, item.variants.map((v) => v.spelling))}
      {/if}
    </header>

    <!-- a badge's proof, under the title: book, volume and page, and the quote, each reference opening its page -->
    {#if typeof shown === "number" && flags[shown]}
      <ul class="proof pane" id="{uid}-{shown}">
        {#each flags[shown].roots as r (r.id)}
          <li>
            <!-- each root named, the other ones links to them -->
            {#if r.id === item.id}<b dir="rtl" lang="ar">{onLine(r.name)}</b>{:else}<button
                type="button"
                class="root-link"
                onclick={() => onopen({ kind: "item", id: r.id })}><b dir="rtl" lang="ar">{onLine(r.name)}</b></button
              >{/if}
            {#each r.proofs as p, i (i)}
              <span class="cite"
                >{#if p.quote}<span class="quote" dir="rtl" lang="ar">«{onLine(p.quote)}»</span>
                {/if}<RefButton book={p.book} pageId={p.page_id} volume={p.volume} page={p.page} at={placeOf(p)} /></span
              >
            {/each}
          </li>
        {/each}
      </ul>
    {:else if shown === "spellings"}
      <ul class="proof pane" id="{uid}-spellings">
        {#each item.variants as v (v.spelling)}
          <li>
            <b class="variant" dir="rtl" lang="ar">{onLine(v.spelling)}</b>
            {#each v.entries as e, i (i)}
              <span class="cite"
                ><span class="quote" dir="rtl" lang="ar">«{onLine(e.heading)}»</span>
                <RefButton book={e.book} pageId={e.page_id} volume={e.volume} page={e.page} /></span
              >
            {/each}
            {#each unpaged(v) as b (b.name)}
              <span class="cite quote" dir="rtl" lang="ar">{onLine(b.title)}</span>
            {/each}
          </li>
        {/each}
      </ul>
    {/if}

    {#if item.kind === "root"}
      {#each item.root_meanings as m (m.head)}
        <section class="root-meaning" aria-label={t().rootMeaning}>
          <Meaning meaning={m} />
        </section>
      {/each}
    {/if}

    <p class="counts">
      {#each t().counts(item.counts, item.has_words).split(" · ") as part, i (i)}{#if i}<span class="sep">{" · "}</span>{/if}{@const [n, label] =
          lead(part)}<span class="stat chip">{#if n}<b>{n}</b>{/if}{onLine(label)}</span>{/each}
    </p>
  </div>

  <!-- the other notes: a held item's flag, the review's note, the reference of an unused root, and the entries of a noun
       or particle with no meaning and no link (لا), which says so -->
  {#if item.held || item.note || item.kind === "unused" || item.entries.length}
    <div class="notes pane">
      {#if item.held}<p class="flag" dir="rtl" lang="ar">{onLine(item.held)}</p>{/if}
      {#if item.note}<p class="note" dir="rtl" lang="ar">{onLine(item.note)}</p>{/if}
      {#if item.kind === "unused"}
        <p>{t().unused}</p>
      {:else if item.entries.length && !item.held}
        <p>{t().noMeaningItem}</p>
      {/if}
      {#if item.entries.length}
        <ul class="proofs">
          {#each item.entries as e, i (i)}
            <li>
              <span dir="rtl" lang="ar">{onLine(e.heading)}</span>
              <RefButton book={e.book} pageId={e.page_id} volume={e.volume} page={e.page} />
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}

  {#if item.kind !== "unused"}
    {#key item.id}
      <Tree {item} {focus} {onopen} />
    {/key}
  {/if}
</article>

<style>
  .item {
    padding-block: 1.4em 0.5em;
    border-block-end: 1px solid var(--line);
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 0.6em 0.8em;
    flex-wrap: wrap;
  }
  h2 {
    margin: 0;
    font-size: 2.2em;
    line-height: 1.2;
  }
  /* a note's badge: a pill beside the name, its names in the item's script; open, lit as a pressed pill */
  .badge {
    color: var(--muted);
  }
  .badge[aria-expanded="true"] {
    border-color: var(--glow);
    background: var(--tag);
    box-shadow: 0 0 1em -0.3em var(--glow-soft);
  }
  .badge .sign {
    color: var(--alert);
    margin-inline-end: 0.35em;
  }
  .badge .word,
  .badge .name {
    color: var(--fg);
    font-size: 1.15em;
  }
  .spellings .name,
  .variant {
    color: var(--grey);
  }
  /* the proof under the title: a row per root or spelling, its quotes and references after it */
  .proof {
    list-style: none;
    margin-block: 0.8em 0;
    padding-block: 0.4em;
  }
  .proof li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.3em 1.2em;
    padding-block: 0.5em;
    border-block-start: 1px solid var(--line);
  }
  .proof li:first-child {
    border-block-start: none;
  }
  .proof b {
    font-size: 1.25em;
  }
  /* the other root, a link to it, as the references are */
  .root-link {
    font: inherit;
    padding: 0;
    border: none;
    background: none;
    color: var(--branch);
    text-decoration: underline;
    text-underline-offset: 0.25em;
    cursor: pointer;
  }
  .cite {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.4em;
  }
  /* the root's own meaning: a pane, an accent on its start side */
  .root-meaning {
    margin-block: 0.8em;
    width: fit-content;
    max-width: 100%;
    box-sizing: border-box;
    padding: 0.2em 1.2em;
    border-radius: 1em;
    border: 1px solid var(--edge);
    border-inline-start: 3px solid var(--glow);
    background: linear-gradient(160deg, var(--surface-2), var(--surface));
    box-shadow: var(--shadow);
  }
  .root-meaning :global(.meaning > span) {
    font-size: 1.3em;
    line-height: 1.8;
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4em;
    align-items: baseline;
    margin-block: 0.6em 0;
  }
  .sep {
    font-size: 0;
  }
  .stat {
    padding: 0.2em 0.9em;
  }
  .stat b {
    font-size: 1.3em;
    color: var(--fg);
    margin-inline-end: 0.3em;
  }
  .notes {
    margin-block-start: 1em;
  }
  .notes > :first-child {
    margin-block-start: 0;
  }
  .notes > :last-child {
    margin-block-end: 0;
  }
  .proofs {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .proofs li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.2em 1em;
    padding-block: 0.5em;
    border-block-start: 1px solid var(--line);
  }
  .proofs li:first-child {
    border-block-start: none;
  }
  .quote {
    color: var(--muted);
  }
</style>
