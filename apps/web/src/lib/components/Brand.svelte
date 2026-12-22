<script lang="ts">
  interface Props {
    href?: string;
    compact?: boolean;
    tone?: 'dark' | 'light';
  }

  let { href = '/', compact = false, tone = 'dark' }: Props = $props();
</script>

<a
  {href}
  class="group inline-flex items-center gap-2.5 rounded-md {tone === 'light'
    ? 'text-paper'
    : 'text-ink'}"
  aria-label="KeepSafe — beranda"
>
  <span
    class="grid h-9 w-9 place-items-center rounded-[0.6rem] {tone === 'light'
      ? 'bg-paper text-forest'
      : 'bg-forest text-paper'} shadow-sm"
  >
    <svg width="20" height="20" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 3l7 3v5c0 4.6-2.9 8-7 10-4.1-2-7-5.4-7-10V6l7-3z"
        stroke="currentColor"
        stroke-width="1.9"
        stroke-linejoin="round"
      />
      <path
        d="M9 12l2.1 2.1 4-4.4"
        stroke="#d9953c"
        stroke-width="2.1"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  </span>
  {#if !compact}
    <span class="font-display text-[1.35rem] font-semibold tracking-tight leading-none">KeepSafe</span>
  {/if}
</a>
