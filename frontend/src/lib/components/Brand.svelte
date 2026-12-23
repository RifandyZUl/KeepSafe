<script lang="ts">
  let { href = '/' }: { href?: string } = $props();
</script>

<a {href} class="inline-flex items-center gap-2 rounded-md" aria-label="KeepSafe — beranda">
  <img src="/logo.svg" alt="" width="36" height="40" class="h-10 w-9" />
  <span class="text-[1.3rem] font-extrabold leading-none tracking-tight">
    <span class="text-ink">Keep</span><span class="text-accent">Safe</span>
  </span>
</a>
