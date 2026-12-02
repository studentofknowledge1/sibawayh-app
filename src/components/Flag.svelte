<script lang="ts">
  // A misprint the db flags, with the db's correction when it has one.
  import { onLine } from "../lib/text";
  import { t } from "../lib/ui.svelte";

  let { correct }: { correct?: string | null } = $props();
</script>

<span class="flag"
  >{t().misprint}{#if correct}، {t().correction}: <span dir="rtl" lang="ar">{onLine(correct)}</span>{/if}</span
>
