import { describe, expect, it } from 'vitest';
import {
  dateInputValue,
  formatBytes,
  formatDateOnly,
  formatDateTime,
  formatDaysRemaining,
  formatOffset,
  formatPrice,
  localDateOnly,
  shortId
} from './format';

describe('formatDateOnly', () => {
  it('formats calendar dates without timezone shifts', () => {
    expect(formatDateOnly('2026-03-01')).toBe('1 Mar 2026');
    expect(formatDateOnly('2026-12-31')).toBe('31 Des 2026');
    expect(formatDateOnly('2026-01-01T23:59:59Z')).toBe('1 Jan 2026');
  });

  it('never reformats through the local timezone', () => {
    // A date that would become 2025-12-31 in UTC-5 if parsed as an instant.
    expect(formatDateOnly('2026-01-01')).toBe('1 Jan 2026');
  });

  it('returns a dash for missing values', () => {
    expect(formatDateOnly(null)).toBe('—');
    expect(formatDateOnly(undefined)).toBe('—');
    expect(formatDateOnly('')).toBe('—');
  });
});

describe('formatDateTime', () => {
  it('formats instants in the requested IANA timezone', () => {
    const value = '2026-06-15T00:30:00Z';
    expect(formatDateTime(value, 'Asia/Jakarta')).toBe('15 Jun 2026, 07.30');
    expect(formatDateTime(value, 'America/New_York')).toBe('14 Jun 2026, 20.30');
  });

  it('returns a dash for missing or invalid input', () => {
    expect(formatDateTime(null)).toBe('—');
    expect(formatDateTime('not-a-date')).toBe('not-a-date');
  });
});

describe('formatPrice', () => {
  it('groups thousands with dots and a decimal comma', () => {
    expect(formatPrice('12500000', 'IDR')).toBe('IDR 12.500.000');
    expect(formatPrice('12500000.50', 'IDR')).toBe('IDR 12.500.000,50');
    expect(formatPrice('12500000.5', 'USD')).toBe('USD 12.500.000,50');
    expect(formatPrice('999', 'IDR')).toBe('IDR 999');
  });

  it('never rounds through floating point and tolerates unknown shapes', () => {
    expect(formatPrice('9007199254740993.99', 'IDR')).toBe('IDR 9.007.199.254.740.993,99');
    expect(formatPrice('gratis', 'IDR')).toBe('IDR gratis');
    expect(formatPrice(null)).toBe('—');
  });
});

describe('formatDaysRemaining', () => {
  it('describes remaining and elapsed days', () => {
    expect(formatDaysRemaining(null)).toBe('Tanggal berakhir belum diketahui');
    expect(formatDaysRemaining(0)).toBe('Berakhir hari ini');
    expect(formatDaysRemaining(1)).toBe('Tersisa 1 hari');
    expect(formatDaysRemaining(30)).toBe('Tersisa 30 hari');
    expect(formatDaysRemaining(-1)).toBe('Lewat 1 hari');
    expect(formatDaysRemaining(-12)).toBe('Lewat 12 hari');
  });
});

describe('helpers', () => {
  it('formats offsets', () => {
    expect(formatOffset(30)).toBe('30 hari sebelum berakhir');
    expect(formatOffset(0)).toBe('Pada hari berakhir');
  });

  it('formats byte sizes', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(1024)).toBe('1 KB');
    expect(formatBytes(15 * 1024 * 1024)).toBe('15 MB');
    expect(formatBytes(null)).toBe('—');
  });

  it('converts timestamps into date input values', () => {
    expect(dateInputValue('2026-03-01')).toBe('2026-03-01');
    expect(dateInputValue(null)).toBe('');
  });

  it('shortens identifiers', () => {
    expect(shortId('12345678-aaaa-bbbb-cccc-1234567890ab')).toBe('12345678');
  });
});

describe('localDateOnly', () => {
  it('keeps the calendar date of the device, also right after midnight', () => {
    expect(localDateOnly(new Date(2026, 0, 5, 0, 5))).toBe('2026-01-05');
    expect(localDateOnly(new Date(2026, 11, 31, 23, 55))).toBe('2026-12-31');
  });
});
