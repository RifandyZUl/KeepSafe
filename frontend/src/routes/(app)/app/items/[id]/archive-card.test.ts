import { expect, it } from 'vitest';
import type { WarrantyView } from '#lib/types';
import { mainWarranty } from './archive-card';

const pick = (...days: (number | null)[]) =>
  mainWarranty(days.map((days_remaining) => ({ days_remaining }) as WarrantyView))?.days_remaining;

it('picks the warranty ending soonest, then the last expired, then an undated one', () => {
  expect(pick(null, -5, 300, 0, 20)).toBe(0);
  expect(pick(null, -400, -5)).toBe(-5);
  expect(pick(null)).toBeNull();
  expect(pick()).toBeUndefined();
});
