<script lang="ts">
  import type { Snippet } from 'svelte';

  let { children }: { children: Snippet } = $props();

  let hidden = $state(false);
  let last = 0;

  function onscroll() {
    const y = Math.max(0, window.scrollY);
    // Getaran kecil jari di layar sentuh tidak boleh membuat navbar berkedip.
    if (Math.abs(y - last) < 6) return;
    hidden = y > last && y > 64;
    last = y;
  }
</script>

<svelte:window {onscroll} />

<!-- Muncul lagi saat digulir ke atas atau saat isinya mendapat fokus keyboard. -->
<header
  class="brand-bar sticky top-0 z-30 transition-transform duration-300 has-focus-visible:translate-y-0 {hidden
    ? '-translate-y-full'
    : ''}"
>
  {@render children()}
</header>
