<script lang="ts">
  import { page } from '$app/state';
  import Brand from '#lib/components/Brand.svelte';
  import Icon, { type IconName } from '#lib/components/Icon.svelte';

  let { data, children } = $props();

  interface NavItem {
    href: string;
    label: string;
    icon: IconName;
    exact?: boolean;
  }

  const primary: NavItem[] = [
    { href: '/app', label: 'Dasbor', icon: 'archive', exact: true },
    { href: '/app/items', label: 'Barang', icon: 'box' },
    { href: '/app/documents', label: 'Dokumen', icon: 'file-text' },
    { href: '/app/reminders', label: 'Pengingat', icon: 'bell' }
  ];

  const secondary: NavItem[] = [
    { href: '/app/settings/security', label: 'Keamanan', icon: 'lock' },
    { href: '/app/settings/privacy', label: 'Privasi & data', icon: 'shield' }
  ];

  function isActive(item: NavItem, pathname: string): boolean {
    if (item.exact) return pathname === item.href;
    return pathname === item.href || pathname.startsWith(`${item.href}/`);
  }

  const mobileNav: NavItem[] = [...primary, secondary[0]];

  const year = new Date().getFullYear();
</script>

<div class="min-h-screen lg:flex">
  <!-- Desktop sidebar -->
  <aside class="sticky top-0 hidden h-screen w-64 shrink-0 flex-col border-r border-line bg-card/80 lg:flex">
    <div class="px-5 pb-4 pt-5">
      <Brand href="/app" />
    </div>
    <nav aria-label="Navigasi area pengguna" class="flex-1 px-3">
      <ul class="grid gap-0.5">
        {#each primary as item}
          {@const active = isActive(item, page.url.pathname)}
          <li>
            <a
              href={item.href}
              aria-current={active ? 'page' : undefined}
              class="flex items-center gap-2.5 rounded-lg px-3 py-2.5 text-[0.92rem] font-medium transition-colors {active
                ? 'bg-forest text-paper'
                : 'text-ink-soft hover:bg-paper-deep hover:text-ink'}"
            >
              <Icon name={item.icon} size={18} />
              {item.label}
            </a>
          </li>
        {/each}
      </ul>
      <p class="mt-6 px-3 font-sans text-[0.68rem] font-bold uppercase tracking-[0.14em] text-ink-faint">
        Pengaturan
      </p>
      <ul class="mt-2 grid gap-0.5">
        {#each secondary as item}
          {@const active = isActive(item, page.url.pathname)}
          <li>
            <a
              href={item.href}
              aria-current={active ? 'page' : undefined}
              class="flex items-center gap-2.5 rounded-lg px-3 py-2.5 text-[0.92rem] font-medium transition-colors {active
                ? 'bg-forest text-paper'
                : 'text-ink-soft hover:bg-paper-deep hover:text-ink'}"
            >
              <Icon name={item.icon} size={18} />
              {item.label}
            </a>
          </li>
        {/each}
      </ul>
    </nav>
    <div class="border-t border-line p-4">
      <div class="flex items-center gap-2.5">
        <span class="grid h-9 w-9 shrink-0 place-items-center rounded-full bg-paper-deep text-ink-soft">
          <Icon name="user" size={17} />
        </span>
        <div class="min-w-0">
          <p class="truncate text-sm font-semibold" title={data.user.email}>{data.user.email}</p>
          <p class="truncate text-xs text-ink-faint">Zona waktu: {data.user.timezone}</p>
        </div>
      </div>
      <form method="POST" action="/logout" class="mt-3">
        <button class="btn btn-secondary btn-sm w-full" type="submit">
          <Icon name="logout" size={15} /> Keluar
        </button>
      </form>
    </div>
  </aside>

  <div class="flex min-w-0 flex-1 flex-col">
    <!-- Mobile / tablet top bar -->
    <header class="sticky top-0 z-30 flex items-center justify-between gap-3 border-b border-line bg-paper/95 px-4 py-3 backdrop-blur lg:hidden">
      <Brand href="/app" />
      <div class="flex items-center gap-1.5">
        <a href="/app/settings/privacy" class="btn btn-ghost btn-sm" aria-label="Privasi dan data">
          <Icon name="shield" size={18} />
        </a>
        <form method="POST" action="/logout">
          <button class="btn btn-ghost btn-sm" type="submit" aria-label="Keluar dari akun">
            <Icon name="logout" size={18} />
          </button>
        </form>
      </div>
    </header>

    <main id="main" class="mx-auto w-full max-w-5xl flex-1 px-4 pb-28 pt-6 sm:px-6 lg:px-10 lg:pb-14 lg:pt-9">
      {@render children()}
    </main>

    <footer class="hidden border-t border-line px-10 py-4 text-xs text-ink-faint lg:block">
      KeepSafe beta · Pengingat hanya tampil di aplikasi, bukan notifikasi yang dijamin terkirim ·
      © {year}
    </footer>
  </div>

  <!-- Mobile bottom navigation -->
  <nav
    aria-label="Navigasi area pengguna"
    class="fixed inset-x-0 bottom-0 z-30 border-t border-line bg-card/95 pb-[env(safe-area-inset-bottom)] backdrop-blur lg:hidden"
  >
    <ul class="mx-auto grid max-w-lg grid-cols-5">
      {#each mobileNav as item}
        {@const active = isActive(item, page.url.pathname)}
        <li>
          <a
            href={item.href}
            aria-current={active ? 'page' : undefined}
            class="flex flex-col items-center gap-0.5 px-1 py-2.5 text-[0.68rem] font-semibold {active
              ? 'text-forest'
              : 'text-ink-faint hover:text-ink'}"
          >
            <span class="grid h-7 w-12 place-items-center rounded-full {active ? 'bg-forest-soft' : ''}">
              <Icon name={item.icon} size={19} />
            </span>
            {item.label}
          </a>
        </li>
      {/each}
    </ul>
  </nav>
</div>
