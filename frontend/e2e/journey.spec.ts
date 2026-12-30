import { randomUUID } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import { expectAccessible, totp, trackErrors, verificationLink } from './helpers';

const PASSWORD = randomUUID();
const PDF = Buffer.from(
  '%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n% padding padding padding\n' +
    'trailer\n<< /Root 1 0 R >>\nstartxref\n0\n%%EOF\n',
);

// One test on purpose: each step needs the state left by the previous one, and
// sign-up is limited to 10 per hour per IP address.
test('daftar, garansi, unggah, ekspor, lalu hapus akun', async ({ page }, info) => {
  test.setTimeout(180_000);
  const errors = trackErrors(page, { allowStatus: 401 });
  const email = `e2e-${info.project.name}-${Date.now()}@example.test`;

  await test.step('daftar dan verifikasi email', async () => {
    await page.goto('/register');
    await page.fill('#email', email);
    await page.fill('#password', PASSWORD);
    await page.fill('#confirm_password', PASSWORD);
    await page.getByRole('button', { name: /Daftar/ }).click();
    await expect(page.getByText('Periksa kotak masuk Anda')).toBeVisible();
    await page.goto(await verificationLink(email));
    await expectAccessible(page);
    await page.fill('#password', PASSWORD);
    await page.getByRole('button', { name: 'Verifikasi email' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Email berhasil diverifikasi');
  });

  await test.step('masuk', async () => {
    await page.goto('/login');
    await page.fill('#email', email);
    await page.fill('#password', PASSWORD);
    await page.getByRole('button', { name: /^Masuk/ }).click();
    await expect(page).toHaveURL(/\/app$/);
    await expectAccessible(page);
  });

  await test.step('keluar lalu masuk lagi', async () => {
    await page.getByRole('button', { name: 'Akun', exact: true }).click();
    await page.getByRole('button', { name: 'Keluar dari akun' }).click();
    await expect(page).toHaveURL(/\/login$/);
    await page.fill('#email', email);
    await page.fill('#password', PASSWORD);
    await page.getByRole('button', { name: /^Masuk/ }).click();
    await expect(page).toHaveURL(/\/app$/);
  });

  await test.step('tambah barang dan garansi', async () => {
    await page.goto('/app/items/new');
    await expectAccessible(page);
    await page.fill('#name', 'Laptop E2E');
    await page.fill('#price', '12500000.50');
    await page.getByRole('button', { name: 'Simpan barang' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Laptop E2E');
    await expect(page.getByText('12.500.000,50')).toBeVisible();

    // Seven days left: the worker delivers a reminder that is checked below.
    const end = new Date(Date.now() + 7 * 86_400_000).toISOString().slice(0, 10);
    await page.fill('#new-provider', 'Garansi resmi');
    await page.fill('#new-end', end);
    await page.getByRole('button', { name: 'Tambah garansi' }).click();
    await expect(page.getByRole('heading', { name: 'Garansi resmi' })).toBeVisible();
    await expect(page.getByText('Segera berakhir').first()).toBeVisible();
    await expect(page.getByRole('region', { name: 'Kartu arsip' })).toContainText('tersisa');
    await expectAccessible(page);
  });

  await test.step('pencarian barang langsung saat mengetik', async () => {
    await page.goto('/app/items');
    const search = page.getByRole('searchbox', { name: 'Cari barang' });
    await search.pressSequentially('tidak ada', { delay: 60 });
    await expect(page.getByText('Tidak ada barang yang cocok')).toBeVisible();
    await expect(search).toBeFocused();
    await expect(search).toHaveValue('tidak ada');
    await page.getByRole('link', { name: 'Tampilkan semua barang' }).click();
    await expect(page.getByRole('link', { name: 'Laptop E2E' })).toBeVisible();
    await expect(search).toHaveValue('');

    // Teks dihapus saat pencarian lama masih berjalan: hasil lama tidak boleh menang.
    await page.route('**/__data.json?*search=zzz*', async (route) => {
      await new Promise((resolve) => setTimeout(resolve, 1500));
      await route.continue().catch(() => {});
    });
    const started = page.waitForRequest(/__data\.json\?.*search=zzz/);
    await search.fill('zzz');
    await started;
    await search.fill('');
    await page.waitForTimeout(2500);
    await expect(page).toHaveURL(/\/app\/items$/);
    await expect(page.getByRole('link', { name: 'Laptop E2E' })).toBeVisible();
  });

  await test.step('unggah, pindai, unduh', async () => {
    await page.goto('/app/documents');
    await page.fill('#doc-title', 'Nota E2E');
    await page.selectOption('#doc-item', { label: 'Laptop E2E' });
    await page.setInputFiles('#doc-file', { name: 'nota.txt', mimeType: 'text/plain', buffer: PDF });
    await expect(page.locator('#doc-file-error')).toContainText('Hanya berkas PDF, JPG, atau PNG');
    const dropped = await page.evaluateHandle((text) => {
      const data = new DataTransfer();
      data.items.add(new File([text], 'nota.pdf', { type: 'application/pdf' }));
      return data;
    }, PDF.toString('latin1'));
    await page.getByRole('group', { name: /^Berkas/ }).dispatchEvent('drop', { dataTransfer: dropped });
    await page.getByRole('button', { name: /Unggah & pindai/ }).click();
    await expect(page.getByText('Dokumen tersedia', { exact: true })).toBeVisible({ timeout: 30_000 });
    await expectAccessible(page);
    const download = page.waitForEvent('download');
    await page.locator('#unggah').getByRole('link', { name: 'Unduh' }).click();
    expect(readFileSync(await (await download).path()).equals(PDF)).toBe(true);
  });

  await test.step('ubah dokumen, garansi, dan barang', async () => {
    await page.goto('/app/documents');
    await page.getByRole('link', { name: 'Nota E2E' }).first().click();
    await page.selectOption('#link-warranty', { index: 1 });
    await page.getByRole('button', { name: 'Tautkan', exact: true }).click();
    await expect(page.getByText('Dokumen ditautkan ke garansi.')).toBeVisible();
    await page.getByRole('button', { name: 'Ubah', exact: true }).click();
    await expectAccessible(page);
    await page.fill('#edit-title', 'Nota E2E baru');
    await page.getByRole('button', { name: 'Simpan perubahan' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Nota E2E baru');

    await page.getByRole('link', { name: /^Garansi resmi/ }).click();
    await expect(page.getByRole('link', { name: 'Nota E2E baru' }).first()).toBeVisible();
    await page.getByRole('button', { name: 'Ubah', exact: true }).click();
    await expectAccessible(page);
    await page.fill('[id^="w-"][id$="-provider"]', 'Garansi toko');
    await page.getByRole('button', { name: 'Simpan garansi' }).click();
    await expect(page.getByRole('heading', { name: 'Garansi toko' })).toBeVisible();
    await page.getByRole('button', { name: 'Ubah barang' }).click();
    await page.fill('#edit-name', 'Laptop E2E baru');
    await page.getByRole('button', { name: 'Simpan perubahan' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Laptop E2E baru');
  });

  await test.step('pengingat dan halaman lain lolos audit aksesibilitas', async () => {
    await expect(async () => {
      await page.goto('/app/reminders');
      await expect(page.getByRole('button', { name: /^Tandai sudah dibaca/ })).toBeVisible({ timeout: 1000 });
    }).toPass({ timeout: 15_000 });
    for (const path of ['/app/items', '/app/reminders', '/app/settings/security']) {
      await page.goto(path);
      await expectAccessible(page);
    }
  });

  await test.step('verifikasi dua langkah', async () => {
    await page.goto('/app/settings/security');
    await page.fill('#two-factor-password', PASSWORD);
    await page.getByRole('button', { name: 'Siapkan verifikasi dua langkah' }).click();
    await expect(page.getByRole('img', { name: /^Kode QR/ })).toBeVisible();
    await expectAccessible(page);
    const uri = await page.getByRole('link', { name: 'tautan ini' }).getAttribute('href');
    const secret = new URL(uri!).searchParams.get('secret')!;
    await page.fill('#two-factor-code', totp(secret));
    await page.getByRole('button', { name: 'Aktifkan', exact: true }).click();
    await expect(page.getByText('Verifikasi dua langkah aktif.')).toBeVisible();

    await page.getByRole('button', { name: 'Akun', exact: true }).click();
    await page.getByRole('button', { name: 'Keluar dari akun' }).click();
    await expect(page).toHaveURL(/\/login$/);
    await page.fill('#email', email);
    await page.fill('#password', PASSWORD);
    await page.getByRole('button', { name: /^Masuk/ }).click();
    await expect(page.locator('#code')).toBeFocused();
    await expectAccessible(page);
    // A code works once, so sign in with the next one.
    await page.fill('#code', totp(secret, 1));
    await page.getByRole('button', { name: /^Masuk/ }).click();
    await expect(page).toHaveURL(/\/app$/);
  });

  await test.step('ekspor data', async () => {
    await page.goto('/app/settings/privacy');
    await page.fill('#export-password', PASSWORD);
    await page.getByRole('button', { name: 'Minta ekspor' }).click();
    const link = page.getByRole('link', { name: 'Unduh ZIP' });
    await expect(link).toBeVisible({ timeout: 30_000 });
    const download = page.waitForEvent('download');
    await link.click();
    const zip = readFileSync(await (await download).path());
    expect(zip.subarray(0, 2).toString()).toBe('PK');
    expect(zip.includes('metadata.json')).toBe(true);
  });

  await test.step('hapus akun menutup akses', async () => {
    await page.getByRole('button', { name: 'Saya ingin menghapus akun' }).click();
    const submit = page.getByRole('button', { name: 'Hapus akun secara permanen' });
    await page.fill('#delete-password', PASSWORD);
    await expect(submit).toBeDisabled();
    await page.fill('#delete-confirmation', 'HAPUS AKUN');
    await expectAccessible(page);
    await submit.click();
    await expect(page).not.toHaveURL(/\/app/);
    await page.goto('/app');
    await expect(page).toHaveURL(/\/login/);
    await page.fill('#email', email);
    await page.fill('#password', PASSWORD);
    await page.getByRole('button', { name: /^Masuk/ }).click();
    await expect(page.getByRole('alert')).toContainText('Email atau kata sandi tidak valid.');
  });

  expect(errors).toEqual([]);
});
