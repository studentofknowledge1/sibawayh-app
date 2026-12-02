<script lang="ts">
  // The virtual Arabic keyboard: the letters in the rows of the usual Arabic layout, the harakat
  // the search takes, a space and a delete; each key is a button that types into the search field.
  import { t } from "../lib/ui.svelte";

  interface Props {
    ontype: (s: string) => void;
    ondelete: () => void;
  }
  let { ontype, ondelete }: Props = $props();

  const ROWS = ["ضصثقفغعهخحجد", "شسيبلاتنمكط", "ئءؤرىةوزظذ", "أإآ"].map((r) => [...r]);
  const MARKS = [
    ["fatha", "َ"],
    ["damma", "ُ"],
    ["kasra", "ِ"],
    ["sukun", "ْ"],
    ["shadda", "ّ"],
    ["fathatan", "ً"],
    ["dammatan", "ٌ"],
    ["kasratan", "ٍ"],
  ] as const;
</script>

<div class="keyboard glass" role="group" aria-label={t().keyboardKeys} dir="rtl" lang="ar">
  {#each ROWS as row, i (i)}
    <div class="row">
      {#each row as k (k)}<button type="button" class="pill" onclick={() => ontype(k)}>{k}</button>{/each}
    </div>
  {/each}
  <div class="row">
    {#each MARKS as [name, mark] (name)}
      <button type="button" class="pill" aria-label={t().keys[name]} title={t().keys[name]} onclick={() => ontype(mark)}
        >ـ{mark}</button
      >
    {/each}
  </div>
  <div class="row">
    <button type="button" class="pill wide" aria-label={t().keys.space} onclick={() => ontype(" ")}>␣</button>
    <button type="button" class="pill" aria-label={t().keys.backspace} title={t().keys.backspace} onclick={ondelete}>⌫</button>
  </div>
</div>

<style>
  .keyboard {
    display: grid;
    gap: 0.3em;
    padding: 0.6em 1.2em;
    border-width: 0 0 1px;
    box-shadow: none;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3em;
  }
  button {
    min-inline-size: 2.4em;
    font-size: 1.2em;
    padding: 0.15em 0.35em;
    border-radius: 0.6em;
  }
  .wide {
    min-inline-size: 12em;
  }
</style>
