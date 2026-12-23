<script lang="ts">
  import Icon from './Icon.svelte';

  function toggle() {
    const dark = document.documentElement.classList.toggle('dark');
    const secure = location.protocol === 'https:' ? '; Secure' : '';
    // Dibaca hooks.server.ts agar halaman berikutnya langsung dirender sesuai tema.
    document.cookie = `theme=${dark ? 'dark' : 'light'}; Path=/; Max-Age=31536000; SameSite=Lax${secure}`;
  }
</script>

<button
  class="btn btn-ghost btn-sm px-2"
  type="button"
  aria-label="Ganti mode gelap/terang"
  title="Ganti mode gelap/terang"
  onclick={toggle}
>
  <Icon name="moon" size={18} class="dark:hidden" />
  <Icon name="sun" size={18} class="hidden dark:block" />
</button>
