<script lang="ts">
  import '@fontsource-variable/fraunces';
  import '@fontsource-variable/plus-jakarta-sans';
  import '../app.css';
  import { navigating } from '$app/state';

  let { children } = $props();
</script>

{#if navigating.to}
  <div class="nav-progress" aria-hidden="true"></div>
{/if}

{@render children()}
