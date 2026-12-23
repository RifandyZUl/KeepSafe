import { expect, test } from '@playwright/test';
import { expectAccessible, expectHydrated, trackErrors } from './helpers';

test.describe('halaman publik', () => {
  test('landing terhidrasi dengan header keamanan dan tanpa galat konsol', async ({ page, request }) => {
    const errors = trackErrors(page);
    const response = await page.goto('/');
    expect(response?.status()).toBe(200);
    await expect(page.locator('html')).toHaveAttribute('lang', 'id');
    await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
    await expect(page.getByRole('heading', { level: 1 }).first()).toContainText('Bukti kepemilikan');
    await expectHydrated(page);
    expect(errors).toEqual([]);

    const headers = (await request.get('/')).headers();
    expect(headers['x-frame-options']).toBe('DENY');
    expect(headers['content-security-policy']).toContain("default-src 'self'");
    expect(headers['content-security-policy']).toContain("object-src 'none'");
    expect(headers['content-security-policy']).toContain("frame-ancestors 'none'");
    expect(headers['cache-control']).toBe('private, no-store');
    expect(headers['access-control-allow-origin']).toBeUndefined();
  });

  test('landing tidak meluber horizontal di layar ponsel', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    const errors = trackErrors(page);
    await page.goto('/');
    await expectHydrated(page);
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow).toBeLessThanOrEqual(1);
    // Bagian hero memakai overflow-hidden, jadi teks terpotong tidak terlihat di atas.
    const title = await page.getByRole('heading', { level: 1 }).evaluate((h) => h.scrollWidth - h.clientWidth);
    expect(title).toBeLessThanOrEqual(0);
    expect(errors).toEqual([]);
  });

  test('navbar hilang saat digulir turun dan kembali saat digulir naik', async ({ page }) => {
    await page.goto('/legal/privacy');
    await expectHydrated(page);
    const navbar = page.getByRole('banner');
    await page.evaluate(() => window.scrollTo({ top: 900, behavior: 'instant' }));
    await expect(navbar).not.toBeInViewport();
    await page.evaluate(() => window.scrollTo({ top: 600, behavior: 'instant' }));
    await expect(navbar).toBeInViewport();
  });

  test('halaman hukum dapat dibuka dan halaman masuk ditandai noindex', async ({ page, request }) => {
    const errors = trackErrors(page);
    for (const path of ['/legal/privacy', '/legal/terms']) {
      const response = await page.goto(path);
      expect(response?.status(), path).toBe(200);
      await expect(page.getByRole('heading', { level: 1 }).first(), path).toBeVisible();
    }
    const loginHeaders = (await request.get('/login')).headers();
    expect(loginHeaders['x-robots-tag']).toContain('noindex');
    expect(errors).toEqual([]);
  });

  test('halaman autentikasi menampilkan formulir dan tautan hukum', async ({ page }) => {
    const errors = trackErrors(page);
    await page.goto('/login');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Masuk ke arsip Anda');
    await expect(page.locator('#email')).toBeVisible();
    await expect(page.locator('#password')).toBeVisible();

    await page.goto('/register');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Mulai arsip pribadi Anda');
    await expect(page.locator('#password')).toHaveAttribute('minlength', '15');
    await expect(page.getByRole('link', { name: 'Ketentuan Penggunaan' }).first()).toHaveAttribute(
      'href',
      '/legal/terms',
    );
    await expect(page.getByRole('link', { name: 'Kebijakan Privasi' }).first()).toHaveAttribute(
      'href',
      '/legal/privacy',
    );

    await page.goto('/forgot-password');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Lupa kata sandi?');
    expect(errors).toEqual([]);
  });

  test('formulir daftar menolak konfirmasi kata sandi yang berbeda', async ({ page }) => {
    const errors = trackErrors(page, { allowStatus: 422 });
    await page.goto('/register');
    await page.fill('#email', `e2e-${Date.now()}@example.test`);
    await page.fill('#password', 'frasa sandi panjang pertama');
    await page.fill('#confirm_password', 'frasa sandi panjang berbeda');
    await page.getByRole('button', { name: /Daftar/ }).click();
    await expect(page.getByRole('alert')).toContainText('Periksa kembali isian yang ditandai.');
    await expect(page.locator('#confirm-error')).toContainText('Konfirmasi kata sandi tidak sama.');
    expect(page.url()).toContain('/register');
    expect(errors).toEqual([]);
  });

  test('login dengan kredensial salah menampilkan pesan generik', async ({ page }) => {
    const errors = trackErrors(page, { allowStatus: 401 });
    await page.goto('/login');
    await page.fill('#email', `e2e-${Date.now()}@example.test`);
    await page.fill('#password', 'kata sandi yang salah tetapi cukup panjang');
    await page.getByRole('button', { name: /^Masuk/ }).click();
    await expect(page.getByRole('alert')).toContainText('Email atau kata sandi tidak valid.');
    expect(errors).toEqual([]);
  });

  test('halaman privat mengalihkan ke login dan mempertahankan tujuan', async ({ page }) => {
    await page.goto('/app/items?search=x');
    await expect(page).toHaveURL(/\/login\?next=%2Fapp%2Fitems%3Fsearch%3Dx$/);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Masuk ke arsip Anda');
  });

  test('rute tak dikenal menampilkan halaman 404', async ({ page }) => {
    const errors = trackErrors(page, { allowStatus: 404 });
    const response = await page.goto('/tidak-ada-halaman-ini');
    expect(response?.status()).toBe(404);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Halaman tidak ditemukan');
    await expect(page.getByRole('link', { name: 'Kembali ke beranda' })).toBeVisible();
    const headers = response?.headers() ?? {};
    expect(headers['x-frame-options']).toBe('DENY');
    expect(errors).toEqual([]);
  });

  test('email yang diketik sebelum JavaScript siap tidak terhapus', async ({ page }) => {
    let release = () => {};
    let held = Promise.resolve();
    await page.route('**/_app/immutable/**/*.js', async (route) => {
      await held;
      await route.continue();
    });
    for (const path of ['/login', '/register', '/forgot-password']) {
      held = new Promise<void>((resolve) => (release = resolve));
      await page.goto(path, { waitUntil: 'commit' });
      await page.fill('#email', 'cepat@example.test');
      release();
      await expectHydrated(page);
      await expect(page.locator('#email')).toHaveValue('cepat@example.test');
    }
  });

  test('latar putih secara bawaan dan mode gelap bertahan setelah muat ulang', async ({ page }) => {
    const background = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    await page.goto('/');
    await expectHydrated(page);
    expect(await background()).toBe('rgb(255, 255, 255)');

    await page.getByRole('button', { name: 'Ganti mode gelap/terang' }).click();
    const dark = await background();
    expect(dark).not.toBe('rgb(255, 255, 255)');

    // Sudah gelap di HTML dari server, jadi tidak berkedip putih.
    const response = await page.goto('/login');
    expect(await response?.text()).toContain('<html lang="id" class="dark">');
    expect(await background()).toBe(dark);

    await expectHydrated(page);
    await page.getByRole('button', { name: 'Ganti mode gelap/terang' }).click();
    await page.reload();
    expect(await background()).toBe('rgb(255, 255, 255)');
  });

  test('halaman publik lolos audit aksesibilitas WCAG 2.2 AA', async ({ page }) => {
    test.slow(); // enam halaman dalam satu tes
    for (const path of ['/', '/legal/privacy', '/legal/terms', '/login', '/register', '/forgot-password']) {
      await page.goto(path);
      await expectAccessible(page);
    }
  });
});
