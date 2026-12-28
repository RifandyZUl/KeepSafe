<script lang="ts">
  import { afterNavigate } from '$app/navigation';
  import { page } from '$app/state';
  import Brand from '#lib/components/Brand.svelte';
  import Icon, { type IconName } from '#lib/components/Icon.svelte';
  import NavBar from '#lib/components/NavBar.svelte';
  import ThemeToggle from '#lib/components/ThemeToggle.svelte';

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

  const year = new Date().getFullYear();

  let menu: HTMLElement;
  afterNavigate(() => menu.hidePopover());
</script>

<div class="flex min-h-screen flex-col">
  <NavBar>
    <div class="flex items-center gap-6">
      <Brand href="/app" />
      <nav aria-label="Navigasi area pengguna" class="hidden md:block">
        <ul class="flex items-center gap-1">
          {#each primary as item}
            <li>
              <a
                href={item.href}
                aria-current={isActive(item, page.url.pathname) ? 'page' : undefined}
                class="bar-link inline-flex items-center gap-2"
              >
                <Icon name={item.icon} size={17} /> {item.label}
              </a>
            </li>
          {/each}
        </ul>
      </nav>
    </div>
    <div class="flex items-center gap-1">
      <ThemeToggle />
      <button class="btn btn-ghost btn-sm" type="button" popovertarget="menu-akun">
        <Icon name="user" size={18} /> Akun
      </button>
    </div>
  </NavBar>

  <div bind:this={menu} id="menu-akun" popover class="account-menu">
    <div class="border-b border-line px-3 pb-3 pt-2">
      <p class="truncate text-sm font-semibold" title={data.user.email}>{data.user.email}</p>
      <p class="truncate text-xs text-ink-faint">Zona waktu: {data.user.timezone}</p>
    </div>
    <ul class="mt-2 grid gap-0.5">
      {#each secondary as item}
        <li>
          <a
            href={item.href}
            aria-current={isActive(item, page.url.pathname) ? 'page' : undefined}
            class="flex items-center gap-2.5 rounded-lg px-3 py-2.5 text-[0.92rem] font-medium text-ink-soft hover:bg-muted hover:text-ink aria-[current=page]:bg-brand-soft aria-[current=page]:text-brand-strong"
          >
            <Icon name={item.icon} size={18} /> {item.label}
          </a>
        </li>
      {/each}
    </ul>
    <form method="POST" action="/logout" class="mt-2 border-t border-line pt-2">
      <button
        class="flex w-full cursor-pointer items-center gap-2.5 rounded-lg px-3 py-2.5 text-[0.92rem] font-medium text-ink-soft hover:bg-muted hover:text-ink"
        type="submit"
        aria-label="Keluar dari akun"
      >
        <Icon name="logout" size={18} /> Keluar
      </button>
    </form>
  </div>

  <main id="main" class="mx-auto w-full max-w-6xl flex-1 px-4 pb-28 pt-7 sm:px-6 md:pb-14 md:pt-10">
    {@render children()}
  </main>

  <footer class="mx-auto hidden w-full max-w-6xl border-t border-line px-6 py-4 text-xs text-ink-faint md:block">
    KeepSafe beta · Pengingat hanya tampil di aplikasi, bukan notifikasi yang dijamin terkirim · © {year}
  </footer>

  <!-- Mobile bottom navigation -->
  <nav
    aria-label="Navigasi area pengguna"
    class="fixed inset-x-0 bottom-0 z-30 border-t border-line bg-card/95 pb-[env(safe-area-inset-bottom)] backdrop-blur md:hidden"
  >
    <ul class="mx-auto grid max-w-lg grid-cols-4">
      {#each primary as item}
        {@const active = isActive(item, page.url.pathname)}
        <li>
          <a
            href={item.href}
            aria-current={active ? 'page' : undefined}
            class="flex flex-col items-center gap-0.5 px-1 py-2.5 text-[0.68rem] font-semibold {active
              ? 'text-brand'
              : 'text-ink-faint hover:text-ink'}"
          >
            <span class="grid h-7 w-12 place-items-center rounded-full {active ? 'bg-brand-soft' : ''}">
              <Icon name={item.icon} size={19} />
            </span>
            {item.label}
          </a>
        </li>
      {/each}
    </ul>
  </nav>
</div>
