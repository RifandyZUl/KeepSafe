<script lang="ts">
  import Brand from '#lib/components/Brand.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import NavBar from '#lib/components/NavBar.svelte';
  import ThemeToggle from '#lib/components/ThemeToggle.svelte';

  let { children } = $props();
</script>

<div class="flex min-h-screen flex-col">
  <NavBar>
    <Brand />
    <div class="flex items-center gap-1.5">
      <ThemeToggle />
      <a href="/" class="btn btn-ghost btn-sm">
        <Icon name="arrow-left" size={15} /> Beranda
      </a>
    </div>
  </NavBar>

  <main id="main" class="flex flex-1 items-start justify-center px-4 pb-16 pt-8 sm:items-center sm:px-6">
    <div class="w-full max-w-md">
      {@render children()}
    </div>
  </main>

  <footer class="mx-auto w-full max-w-5xl px-4 pb-8 text-center text-xs text-ink-faint sm:px-6">
    <p>
      <a class="link" href="/legal/privacy">Kebijakan Privasi</a>
      <span aria-hidden="true"> · </span>
      <a class="link" href="/legal/terms">Ketentuan Penggunaan</a>
      <span aria-hidden="true"> · </span>
      Arsip pribadi, akses lewat undangan
    </p>
  </footer>
</div>
