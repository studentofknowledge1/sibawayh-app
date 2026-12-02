<script lang="ts">
  // A node's translations, with a field to add one in a language; without a node, every
  // translation, those whose node the lexicon no longer has listed as such. All as the API gives them.
  import * as api from "../lib/api";
  import { panel, type PanelNode } from "../lib/panel.svelte";
  import { reason, type Said, t } from "../lib/ui.svelte";

  let { node, onopen }: { node?: PanelNode; onopen: (target: api.Target) => void } = $props();

  let list = $state<api.Translation[]>();
  let lang = $state("");
  let text = $state("");
  let error = $state<Said>();

  async function reload(): Promise<void> {
    try {
      list = await api.translations(node?.id);
    } catch (e) {
      error = () => t().error(reason(e));
    }
  }
  // the panel is keyed by its node (SidePanel): the same for the component's life
  const first = () => void reload();
  first();

  async function add(ev: SubmitEvent): Promise<void> {
    ev.preventDefault();
    if (!node) return;
    error = undefined;
    try {
      await api.addTranslation(node.id, lang, text);
      text = "";
      panel.changed++;
      await reload();
    } catch (e) {
      // a duplicate is the API's 409: said plainly, nothing added
      error = () => (e instanceof api.ApiError && e.status === 409 ? t().duplicate : t().error(reason(e)));
    }
  }
</script>

{#if list}
  {#if list.length}
    <ul class="list">
      {#each list as tr (`${tr.target}/${tr.lang}/${tr.text}`)}
        <li>
          {#if !node}
            {#if tr.found}
              <button type="button" class="ref" onclick={() => onopen({ kind: tr.kind, id: tr.target })}
                ><bdi dir="rtl" lang="ar">{tr.label}</bdi></button
              >
            {:else}
              <bdi dir="rtl" lang="ar">{tr.label}</bdi> <span class="flag">({t().gone})</span>
            {/if}
          {/if}
          <bdi class="chip">{tr.lang}</bdi>
          <bdi lang={tr.lang}>{tr.text}</bdi>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="quiet">{t().noTranslations}</p>
  {/if}
{/if}

{#if node}
  <form onsubmit={add}>
    <label>{t().translationLang} <input bind:value={lang} required size="8" dir="ltr" spellcheck="false" /></label>
    <label>{t().translationText} <input bind:value={text} required dir="auto" lang={lang || undefined} /></label>
    <button type="submit" class="pill primary">{t().add}</button>
  </form>
{/if}
{#if error}<p class="error" role="alert">{error()}</p>{/if}

<style>
  form {
    display: grid;
    gap: 0.6em;
    margin-block-start: 1em;
    justify-items: start;
  }
  label {
    display: grid;
    gap: 0.2em;
    justify-self: stretch;
    color: var(--muted);
  }
  input {
    min-inline-size: 0;
    color: var(--fg);
  }
</style>
