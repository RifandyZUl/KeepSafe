import { execFileSync } from 'node:child_process';
import { createHmac } from 'node:crypto';
import AxeBuilder from '@axe-core/playwright';
import { expect, type Page } from '@playwright/test';

/** Collect real browser errors: uncaught exceptions and console errors (which
 * include CSP violations and failed hydration). */
export function trackErrors(page: Page, options: { allowStatus?: number } = {}): string[] {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
  page.on('console', (message) => {
    if (message.type() !== 'error') return;
    const text = message.text();
    // The browser itself logs every failed response (a 404 page, a rejected
    // form action); tests name the one status they expect.
    if (options.allowStatus && text.includes(`status of ${options.allowStatus}`)) return;
    errors.push(`console: ${text}`);
  });
  return errors;
}

/** SvelteKit renders its route announcer only once the page has hydrated. */
export async function expectHydrated(page: Page): Promise<void> {
  await expect(page.locator('#svelte-announcer')).toBeAttached();
}

/** Automated WCAG 2.x A/AA rules in both themes. Catches roughly the machine-checkable part;
 * it does not replace testing with a keyboard and a screen reader. */
export async function expectAccessible(page: Page): Promise<void> {
  // Colors must not be sampled halfway through a hover or theme transition.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  for (const dark of [false, true]) {
    await page.evaluate((on) => document.documentElement.classList.toggle('dark', on), dark);
    const { violations } = await new AxeBuilder({ page })
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
      .analyze();
    const summary = violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`);
    expect(summary, `${page.url()} (${dark ? 'gelap' : 'terang'})`).toEqual([]);
  }
  await page.evaluate(() => document.documentElement.classList.remove('dark'));
}

/** RFC 6238 code, `offset` steps of 30 seconds from now. */
export function totp(secret: string, offset = 0): string {
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
  const bits = [...secret].map((c) => alphabet.indexOf(c).toString(2).padStart(5, '0')).join('');
  const key = Buffer.from(bits.match(/.{8}/g)!.map((byte) => parseInt(byte, 2)));
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000) + offset));
  const mac = createHmac('sha1', key).update(counter).digest();
  const value = mac.readUInt32BE(mac[19] & 15) & 0x7fffffff;
  return String(value % 1_000_000).padStart(6, '0');
}

/** Read the verification link from the file mailer inside the API container. */
export async function verificationLink(email: string): Promise<string> {
  const container = process.env.E2E_API_CONTAINER ?? 'keepsafe-api-1';
  let path = '';
  await expect
    .poll(
      () => {
        const mail = execFileSync(
          'docker',
          ['exec', container, 'sh', '-c', 'grep -lF -- "$1" /data/mail/*.eml | xargs -r cat', 'sh', email],
          { encoding: 'utf8' },
        );
        path = mail.match(/\/verify-email\?token=\w+/)?.[0] ?? '';
        return path;
      },
      { timeout: 15_000 },
    )
    .not.toBe('');
  return path;
}
