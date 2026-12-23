<script lang="ts">
  let { value }: { value: number } = $props();
</script>

<div
  class="h-2.5 w-full overflow-hidden rounded-full bg-muted"
  role="progressbar"
  aria-label="Progres unggahan berkas"
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={value}
>
  <div class="h-full rounded-full bg-brand transition-[width] duration-200" style:width="{value}%"></div>
</div>
