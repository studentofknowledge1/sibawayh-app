<script lang="ts">
  // The side panel (src/lib/panel.svelte.ts): its heading, a close button, and the panel shown. Opened, it takes the
  // focus (its heading, read first); Escape or its button closes it, the focus going back to what opened it.
  import type { Target } from "../lib/api";
  import { closePanel, type Panel } from "../lib/panel.svelte";
  import { t } from "../lib/ui.svelte";
  import Bookmarks from "./Bookmarks.svelte";
  import History from "./History.svelte";
  import Report from "./Report.svelte";
  import Settings from "./Settings.svelte";
  import Translations from "./Translations.svelte";
  import UserData from "./UserData.svelte";

  interface Props {
    shown: Panel;
    onopen: (target: Target) => void;
    onsearch: (q: string) => void;
  }
  let { shown, onopen, onsearch }: Props = $props();

  let heading: HTMLElement | undefined = $state();
  // a panel is mounted for each opening (App keys it)
  $effect(() => heading?.focus());

  function keys(e: KeyboardEvent): void {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    e.preventDefault();
    closePanel();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions: Escape, from any control in it -->
<aside class="panel glass" aria-labelledby="panel-title" onkeydown={keys}>
  <header>
    <h2 id="panel-title" tabindex="-1" bind:this={heading}>
      {#if shown.kind === "translations"}
        {#if shown.node}{t().translationsOf} «<bdi dir="rtl" lang="ar">{shown.node.label}</bdi>»{:else}{t()
            .translations}{/if}
      {:else}
        {t()[shown.kind]}
      {/if}
    </h2>
    <button type="button" class="pill close" aria-label={t().close} onclick={closePanel}>×</button>
  </header>
  {#if shown.kind === "translations"}
    <Translations node={shown.node} {onopen} />
  {:else if shown.kind === "settings"}
    <Settings />
  {:else if shown.kind === "history"}
    <History {onsearch} />
  {:else if shown.kind === "bookmarks"}
    <Bookmarks {onopen} />
  {:else if shown.kind === "report"}
    <Report />
  {:else}
    <UserData />
  {/if}
</aside>

<style>
  .panel {
    position: sticky;
    inset-block-start: 0;
    max-block-size: 100vh;
    overflow-y: auto;
    box-sizing: border-box;
    flex: 0 0 23em;
    max-width: 100%;
    border-width: 0 0 0 0;
    border-inline-start-width: 1px;
    padding: 0.6em 1.3em 2em;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1em;
  }
  h2 {
    font-size: 1.25em;
    font-weight: 600;
  }
  /* a window too narrow for the fan beside the panel (900 px, the smallest: tauri.conf.json): the panel lies over the
     content's end side, the fan keeping its width (its room given back by the margin), under the top bar as beside
     the fan */
  @media (max-width: 1240px) {
    .panel {
      z-index: 5;
      flex-basis: min(23em, 85vw);
      margin-inline-start: calc(-1 * min(23em, 85vw));
    }
  }
  /* the heading takes the focus to be read, not to be acted on */
  h2:focus {
    outline: none;
  }
</style>
