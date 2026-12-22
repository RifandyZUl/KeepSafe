// Human-readable Indonesian labels and tones.
//
// Status is never communicated by colour alone: every badge renders an icon
// and a text label, and `tone` only reinforces the meaning.

import type { IconName } from './components/Icon.svelte';
import type { DocumentCategory, WarrantyStatus } from './types';

export type Tone = 'forest' | 'amber' | 'rust' | 'muted' | 'sky';

export interface StatusInfo {
  label: string;
  tone: Tone;
  icon: IconName;
  description: string;
}

export const WARRANTY_STATUS: Record<WarrantyStatus, StatusInfo> = {
  active: {
    label: 'Aktif',
    tone: 'forest',
    icon: 'check-circle',
    description: 'Masa garansi masih berjalan lebih dari 30 hari lagi.'
  },
  expiring_soon: {
    label: 'Segera berakhir',
    tone: 'amber',
    icon: 'clock',
    description: 'Masa garansi berakhir dalam 30 hari atau kurang.'
  },
  expired: {
    label: 'Kedaluwarsa',
    tone: 'rust',
    icon: 'x-circle',
    description: 'Tanggal berakhir garansi sudah lewat.'
  },
  unknown: {
    label: 'Tanggal tidak diketahui',
    tone: 'muted',
    icon: 'help-circle',
    description: 'Tanggal berakhir belum diisi, jadi status tidak diasumsikan kedaluwarsa.'
  }
};

export const DOCUMENT_STATUS: Record<string, StatusInfo> = {
  pending_upload: {
    label: 'Menunggu unggahan',
    tone: 'muted',
    icon: 'upload',
    description: 'Berkas belum diunggah.'
  },
  scanning: {
    label: 'Sedang dipindai',
    tone: 'sky',
    icon: 'scan',
    description: 'Berkas berada di area karantina dan sedang diperiksa.'
  },
  available: {
    label: 'Tersedia',
    tone: 'forest',
    icon: 'check-circle',
    description: 'Berkas lolos pemindaian dan dapat diunduh.'
  },
  rejected: {
    label: 'Ditolak',
    tone: 'rust',
    icon: 'shield-x',
    description: 'Berkas ditolak dan tidak dapat diunduh.'
  },
  failed: {
    label: 'Pemindaian gagal',
    tone: 'rust',
    icon: 'alert-triangle',
    description: 'Pemindaian tidak selesai. Berkas tidak dapat diakses.'
  },
  deleted: {
    label: 'Dihapus',
    tone: 'muted',
    icon: 'trash',
    description: 'Berkas sudah dihapus.'
  }
};

export const SCAN_RESULT_LABELS: Record<string, string> = {
  clean: 'Bersih — tidak ditemukan tanda bahaya',
  malware_detected: 'Terdeteksi malware atau berkas uji antivirus',
  content_type_unsupported: 'Isi berkas bukan PDF, JPEG, atau PNG yang valid',
  scan_unavailable: 'Layanan pemindaian tidak tersedia saat pemeriksaan',
  object_missing: 'Berkas tidak ditemukan di penyimpanan',
  storage_move_failed: 'Berkas gagal dipindahkan setelah pemindaian',
  pdf_header_invalid: 'Struktur PDF tidak valid (header)',
  pdf_trailer_missing: 'Struktur PDF tidak lengkap (trailer)',
  pdf_active_content: 'PDF memuat konten aktif yang tidak diizinkan',
  jpeg_header_invalid: 'Struktur JPEG tidak valid (header)',
  jpeg_trailer_missing: 'Struktur JPEG tidak lengkap (penanda akhir)',
  jpeg_scan_missing: 'Struktur JPEG tidak lengkap (data gambar)',
  png_header_invalid: 'Struktur PNG tidak valid (header)',
  png_ihdr_missing: 'Struktur PNG tidak lengkap (IHDR)',
  png_iend_missing: 'Struktur PNG tidak lengkap (IEND)',
  empty_file: 'Berkas kosong'
};

export function documentStatusInfo(status: string | null | undefined): StatusInfo {
  return (
    DOCUMENT_STATUS[status ?? ''] ?? {
      label: 'Status tidak dikenal',
      tone: 'muted',
      icon: 'help-circle',
      description: 'Status dokumen tidak dikenali oleh antarmuka.'
    }
  );
}

export function scanResultLabel(code: string | null | undefined): string {
  if (!code) return 'Belum ada hasil pemindaian';
  return SCAN_RESULT_LABELS[code] ?? `Kode pemeriksaan: ${code}`;
}

export const CATEGORY_LABELS: Record<DocumentCategory, string> = {
  receipt: 'Nota / bukti pembelian',
  warranty_card: 'Kartu garansi',
  manual: 'Buku manual',
  other_safe: 'Dokumen aman lainnya'
};

export function categoryLabel(category: string | null | undefined): string {
  return CATEGORY_LABELS[category as DocumentCategory] ?? 'Dokumen';
}

export const REMINDER_STATUS: Record<string, StatusInfo> = {
  scheduled: {
    label: 'Terjadwal',
    tone: 'sky',
    icon: 'clock',
    description: 'Pengingat akan muncul di kotak masuk saat tanggalnya tiba.'
  },
  delivered: {
    label: 'Belum dibaca',
    tone: 'amber',
    icon: 'bell',
    description: 'Pengingat sudah masuk ke kotak masuk aplikasi.'
  },
  read: {
    label: 'Sudah dibaca',
    tone: 'muted',
    icon: 'check-circle',
    description: 'Pengingat sudah ditandai selesai dibaca.'
  },
  cancelled: {
    label: 'Dibatalkan',
    tone: 'muted',
    icon: 'x-circle',
    description: 'Dibatalkan karena jadwal garansi berubah atau garansi dihapus.'
  },
  failed: {
    label: 'Gagal dikirim',
    tone: 'rust',
    icon: 'alert-triangle',
    description: 'Pengingat tidak dapat dikirim ke kotak masuk.'
  }
};

export function reminderStatusInfo(status: string | null | undefined): StatusInfo {
  return (
    REMINDER_STATUS[status ?? ''] ?? {
      label: status || 'Tidak diketahui',
      tone: 'muted',
      icon: 'help-circle',
      description: ''
    }
  );
}

export const EXPORT_STATUS: Record<string, StatusInfo> = {
  queued: {
    label: 'Dalam antrean',
    tone: 'sky',
    icon: 'clock',
    description: 'Permintaan ekspor menunggu diproses oleh worker.'
  },
  processing: {
    label: 'Sedang disiapkan',
    tone: 'sky',
    icon: 'loader',
    description: 'Worker sedang menyusun arsip ZIP.'
  },
  ready: {
    label: 'Siap diunduh',
    tone: 'forest',
    icon: 'check-circle',
    description: 'Arsip siap diunduh selama masa berlakunya belum lewat.'
  },
  expired: {
    label: 'Kedaluwarsa',
    tone: 'muted',
    icon: 'x-circle',
    description: 'Tautan sudah lewat masa berlaku dan arsip telah dibersihkan.'
  },
  failed: {
    label: 'Gagal',
    tone: 'rust',
    icon: 'alert-triangle',
    description: 'Ekspor gagal dibuat. Silakan ajukan permintaan baru.'
  }
};

export function exportStatusInfo(status: string | null | undefined): StatusInfo {
  return (
    EXPORT_STATUS[status ?? ''] ?? {
      label: status || 'Tidak diketahui',
      tone: 'muted',
      icon: 'help-circle',
      description: ''
    }
  );
}

export const TIMEZONES: { value: string; label: string }[] = [
  { value: 'Asia/Jakarta', label: 'WIB — Jakarta, Bandung, Surabaya' },
  { value: 'Asia/Makassar', label: 'WITA — Makassar, Bali, Balikpapan' },
  { value: 'Asia/Jayapura', label: 'WIT — Jayapura, Ambon' },
  { value: 'Asia/Singapore', label: 'Singapura' },
  { value: 'Asia/Kuala_Lumpur', label: 'Kuala Lumpur' },
  { value: 'Asia/Bangkok', label: 'Bangkok' },
  { value: 'Asia/Tokyo', label: 'Tokyo' },
  { value: 'Asia/Seoul', label: 'Seoul' },
  { value: 'Asia/Shanghai', label: 'Shanghai' },
  { value: 'Asia/Kolkata', label: 'Kolkata' },
  { value: 'Asia/Dubai', label: 'Dubai' },
  { value: 'Europe/London', label: 'London' },
  { value: 'Europe/Amsterdam', label: 'Amsterdam' },
  { value: 'Europe/Berlin', label: 'Berlin' },
  { value: 'America/New_York', label: 'New York' },
  { value: 'America/Chicago', label: 'Chicago' },
  { value: 'America/Denver', label: 'Denver' },
  { value: 'America/Los_Angeles', label: 'Los Angeles' },
  { value: 'Australia/Sydney', label: 'Sydney' },
  { value: 'Pacific/Auckland', label: 'Auckland' }
];
