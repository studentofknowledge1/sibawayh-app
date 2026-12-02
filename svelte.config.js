import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

// Svelte 5, runes only: Svelte 4 syntax is a compile error
export default { preprocess: vitePreprocess(), compilerOptions: { runes: true } };
