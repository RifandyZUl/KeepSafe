import { describe, expect, it } from 'vitest';
import {
  CATEGORY_LABELS,
  DOCUMENT_STATUS,
  WARRANTY_STATUS,
  categoryLabel,
  documentStatusInfo,
  exportStatusInfo,
  reminderStatusInfo,
  scanResultLabel
} from './labels';

describe('warranty status labels', () => {
  it('covers every status with an icon and a text label', () => {
    for (const status of ['unknown', 'active', 'expiring_soon', 'expired'] as const) {
      const info = WARRANTY_STATUS[status];
      expect(info.label.length).toBeGreaterThan(0);
      expect(info.icon.length).toBeGreaterThan(0);
      expect(info.description.length).toBeGreaterThan(0);
    }
    expect(WARRANTY_STATUS.expiring_soon.tone).toBe('amber');
    expect(WARRANTY_STATUS.expired.tone).toBe('rust');
    expect(WARRANTY_STATUS.unknown.tone).toBe('muted');
  });
});

describe('document status labels', () => {
  it('describes the lifecycle states', () => {
    expect(documentStatusInfo('available').tone).toBe('forest');
    expect(documentStatusInfo('rejected').tone).toBe('rust');
    expect(documentStatusInfo('scanning').tone).toBe('sky');
    expect(documentStatusInfo('pending_upload').label).toBe('Menunggu unggahan');
    expect(documentStatusInfo('failed').label).toBe('Pemindaian gagal');
  });

  it('falls back safely for unknown states', () => {
    expect(documentStatusInfo('something_new').label).toBe('Status tidak dikenal');
    expect(documentStatusInfo(null).tone).toBe('muted');
    expect(Object.keys(DOCUMENT_STATUS)).toContain('deleted');
  });

  it('never uses the words that imply availability for a rejected file', () => {
    expect(documentStatusInfo('rejected').label).toBe('Ditolak');
  });
});

describe('scan result labels', () => {
  it('maps known codes and keeps unknown codes visible', () => {
    expect(scanResultLabel('clean')).toContain('Bersih');
    expect(scanResultLabel('malware_detected')).toContain('malware');
    expect(scanResultLabel('pdf_active_content')).toContain('konten aktif');
    expect(scanResultLabel('future_code')).toBe('Kode pemeriksaan: future_code');
    expect(scanResultLabel(null)).toBe('Belum ada hasil pemindaian');
  });
});

describe('other labels', () => {
  it('maps categories', () => {
    expect(categoryLabel('receipt')).toBe(CATEGORY_LABELS.receipt);
    expect(categoryLabel('unknown')).toBe('Dokumen');
  });

  it('maps reminder and export statuses', () => {
    expect(reminderStatusInfo('delivered').label).toBe('Belum dibaca');
    expect(reminderStatusInfo('cancelled').tone).toBe('muted');
    expect(exportStatusInfo('ready').tone).toBe('forest');
    expect(exportStatusInfo('expired').label).toBe('Kedaluwarsa');
  });
});
