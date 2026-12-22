import { expect, test, type Page } from '@playwright/test';

/** Collect real browser errors: uncaught exceptions and console errors (which
 * include CSP violations and failed hydration). */
function trackErrors(page: Page, options: { allow404Document?: boolean } = {}): string[] {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
  page.on('console', (message) => {
    if (message.type() !== 'error') return;
    const text = message.text();
    // Navigating directly to a 404 document makes the browser log the failed
    // navigation itself; that is expected and not an application error.
    if (options.allow404Document && text.includes('status of 404')) return;
    errors.push(`console: ${text}`);
  });
  return errors;
}

test.describe('halaman publik', () => {
  test('landing terhidrasi dengan header keamanan dan tanpa galat konsol', async ({ page, request }) => {
    const errors = trackErrors(page);
    const response = await page.goto('/');
    expect(response?.status()).toBe(200);
    await expect(page.locator('html')).toHaveAttribute('lang', 'id');
    await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
    await expect(page.getByRole('heading', { level: 1 }).first()).toContainText('Bukti kepemilikan');
    await page.waitForLoadState('networkidle');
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
    await page.setViewportSize({ width: 390, height: 844 });
    const errors = trackErrors(page);
    await page.goto('/');
    await page.waitForLoadState('networkidle');
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow).toBeLessThanOrEqual(1);
    expect(errors).toEqual([]);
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
    const errors = trackErrors(page);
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
    const errors = trackErrors(page);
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
    const errors = trackErrors(page, { allow404Document: true });
    const response = await page.goto('/tidak-ada-halaman-ini');
    expect(response?.status()).toBe(404);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Halaman tidak ditemukan');
    await expect(page.getByRole('link', { name: 'Kembali ke beranda' })).toBeVisible();
    const headers = response?.headers() ?? {};
    expect(headers['x-frame-options']).toBe('DENY');
    expect(errors).toEqual([]);
  });
});
