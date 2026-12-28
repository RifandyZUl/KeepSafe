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
  class="pointer-events-none sticky top-0 z-30 px-3 pt-3 transition-transform duration-300 has-focus-visible:translate-y-0 sm:px-4 {hidden
    ? '-translate-y-full'
    : ''}"
>
  <div
    class="brand-bar pointer-events-auto mx-auto flex h-16 w-full max-w-6xl items-center justify-between gap-3 rounded-2xl px-3 shadow-lift sm:px-4"
  >
    {@render children()}
  </div>
</header>
