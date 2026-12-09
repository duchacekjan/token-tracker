<script lang="ts">
  import type { Source } from "../types";

  interface Props {
    source: Source;
  }
  let { source }: Props = $props();

  const icons: Record<Source, string> = {
    claude: new URL("../assets/harnesses/claude.svg", import.meta.url).href,
    codex: new URL("../assets/harnesses/codex.svg", import.meta.url).href,
    gemini: new URL("../assets/harnesses/gemini.svg", import.meta.url).href,
    antigravity: new URL("../assets/harnesses/antigravity.svg", import.meta.url).href,
  };
</script>

<img src={icons[source]} class:codex={source === "codex"} alt="" aria-hidden="true" />

<style>
  img {
    width: 1.2em;
    height: 1.2em;
    object-fit: contain;
    vertical-align: -0.2em;
    margin-right: 0.3em;
    pointer-events: none;
  }
  .codex { filter: invert(1); }
  @media (prefers-color-scheme: dark) {
    .codex { filter: none; }
  }
</style>
