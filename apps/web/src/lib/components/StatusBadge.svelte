<script lang="ts">
  import Icon from './Icon.svelte';
  import type { StatusInfo, Tone } from '$lib/labels';

  interface Props {
    info: StatusInfo;
    size?: 'sm' | 'md';
  }

  let { info, size = 'md' }: Props = $props();

  const TONE_CLASSES: Record<Tone, string> = {
    forest: 'bg-forest-soft text-forest-deep border-forest/25',
    amber: 'bg-amber-soft text-[#6a3c0d] border-amber/35',
    rust: 'bg-rust-soft text-[#6f2116] border-rust/30',
    muted: 'bg-paper-deep text-ink-soft border-line-strong/60',
    sky: 'bg-sky-soft text-[#1e3c4c] border-sky-ink/25'
  };
</script>

<span
  class="inline-flex items-center gap-1.5 rounded-full border font-semibold whitespace-nowrap {TONE_CLASSES[
    info.tone
  ]} {size === 'sm' ? 'px-2 py-0.5 text-[0.72rem]' : 'px-2.5 py-1 text-xs'}"
  title={info.description}
>
  <Icon
    name={info.icon}
    size={size === 'sm' ? 13 : 14}
    strokeWidth={2}
    class={info.icon === 'loader' ? 'animate-spin' : ''}
  />
  {info.label}
</span>
