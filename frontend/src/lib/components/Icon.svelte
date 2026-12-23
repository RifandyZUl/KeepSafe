<script lang="ts" module>
  export type IconName =
    | 'archive'
    | 'alert-triangle'
    | 'arrow-left'
    | 'arrow-right'
    | 'bell'
    | 'box'
    | 'check'
    | 'check-circle'
    | 'chevron-left'
    | 'chevron-right'
    | 'clock'
    | 'download'
    | 'edit'
    | 'file-text'
    | 'help-circle'
    | 'info'
    | 'key'
    | 'loader'
    | 'lock'
    | 'logout'
    | 'moon'
    | 'plus'
    | 'scan'
    | 'search'
    | 'settings'
    | 'shield'
    | 'shield-check'
    | 'shield-x'
    | 'sun'
    | 'trash'
    | 'upload'
    | 'user'
    | 'x'
    | 'x-circle';

  const PATHS: Record<IconName, string[]> = {
    moon: ['M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z'],
    sun: [
      'M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0z',
      'M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M18.4 5.6L17 7M7 17l-1.4 1.4'
    ],
    archive: ['M3 7h18v4H3z', 'M5 11v8a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-8', 'M10 15h4'],
    'alert-triangle': ['M12 4l9 16H3L12 4z', 'M12 10v4', 'M12 17.2h.01'],
    'arrow-left': ['M19 12H5', 'M11 6l-6 6 6 6'],
    'arrow-right': ['M5 12h14', 'M13 6l6 6-6 6'],
    bell: ['M6 9a6 6 0 1 1 12 0c0 5 2 6 2 6H4s2-1 2-6z', 'M10 20a2 2 0 0 0 4 0'],
    box: ['M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z', 'M4 7.5l8 4.5 8-4.5', 'M12 12v9'],
    check: ['M5 12.5l4.5 4.5L20 7'],
    'check-circle': ['M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0z', 'M8.2 12.3l2.5 2.5 5-5.3'],
    'chevron-left': ['M15 6l-6 6 6 6'],
    'chevron-right': ['M9 6l6 6-6 6'],
    clock: ['M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0z', 'M12 7v5l3.2 2'],
    download: ['M12 4v12', 'M7 11l5 5 5-5', 'M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2'],
    edit: ['M4 20h4L19 9a2.8 2.8 0 0 0-4-4L4 16v4z', 'M13.5 6.5l4 4'],
    'file-text': [
      'M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8l-5-5z',
      'M14 3v5h5',
      'M9 13h6',
      'M9 17h6'
    ],
    'help-circle': [
      'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0z',
      'M9.5 9.3a2.6 2.6 0 1 1 3.7 2.4c-.8.5-1.2 1-1.2 1.9',
      'M12 17h.01'
    ],
    info: ['M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0z', 'M12 11v6', 'M12 7.8h.01'],
    key: ['M8 19a4 4 0 1 1 0-8 4 4 0 0 1 0 8z', 'M11.2 13.2L20 4.4', 'M16.5 7.9l2.8 2.8', 'M14 10.4l1.8 1.8'],
    loader: ['M12 3a9 9 0 1 0 9 9'],
    lock: ['M6 11h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1z', 'M8 11V8a4 4 0 0 1 8 0v3'],
    logout: ['M10 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h4', 'M15 8l4 4-4 4', 'M19 12H9'],
    plus: ['M12 5v14', 'M5 12h14'],
    scan: [
      'M4 8V6a2 2 0 0 1 2-2h2',
      'M16 4h2a2 2 0 0 1 2 2v2',
      'M20 16v2a2 2 0 0 1-2 2h-2',
      'M8 20H6a2 2 0 0 1-2-2v-2',
      'M7 12h10'
    ],
    search: ['M11 4a7 7 0 1 1 0 14 7 7 0 0 1 0-14z', 'M20 20l-4-4'],
    settings: ['M4 6h9', 'M17 6h3', 'M4 12h3', 'M11 12h9', 'M4 18h7', 'M15 18h5', 'M15 4v4', 'M9 10v4', 'M13 16v4'],
    shield: ['M12 3l7 3v5c0 4.6-2.9 8-7 10-4.1-2-7-5.4-7-10V6l7-3z'],
    'shield-check': ['M12 3l7 3v5c0 4.6-2.9 8-7 10-4.1-2-7-5.4-7-10V6l7-3z', 'M9 12l2.1 2.1 4-4.4'],
    'shield-x': ['M12 3l7 3v5c0 4.6-2.9 8-7 10-4.1-2-7-5.4-7-10V6l7-3z', 'M9.8 9.8l4.4 4.4', 'M14.2 9.8l-4.4 4.4'],
    trash: ['M4 7h16', 'M9 7V4h6v3', 'M6 7l1 13h10l1-13', 'M10 11v6', 'M14 11v6'],
    upload: ['M12 16V4', 'M7 9l5-5 5 5', 'M4 16v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3'],
    user: ['M16 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0z', 'M4 21a8 8 0 0 1 16 0'],
    x: ['M6 6l12 12', 'M18 6L6 18'],
    'x-circle': ['M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0z', 'M9 9l6 6', 'M15 9l-6 6']
  };
</script>

<script lang="ts">
  interface Props {
    name: IconName;
    size?: number;
    class?: string;
    /** Accessible label. When omitted the icon is decorative (`aria-hidden`). */
    label?: string;
    strokeWidth?: number;
  }

  let { name, size = 18, class: className = '', label, strokeWidth = 1.8 }: Props = $props();
</script>

<svg
  xmlns="http://www.w3.org/2000/svg"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={strokeWidth}
  stroke-linecap="round"
  stroke-linejoin="round"
  class={className}
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
  focusable="false"
>
  {#each PATHS[name] as d}
    <path d={d} />
  {/each}
</svg>
