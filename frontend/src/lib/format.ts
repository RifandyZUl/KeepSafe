// Formatting helpers. Calendar dates (`YYYY-MM-DD`) are formatted in UTC so a
// timezone offset can never shift a warranty date by one day.

const MONTHS_ID = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'Mei',
  'Jun',
  'Jul',
  'Agu',
  'Sep',
  'Okt',
  'Nov',
  'Des'
];

function pad2(value: number): string {
  return String(value).padStart(2, '0');
}

/** Format a `DATE` value (no time, no timezone conversion). */
export function formatDateOnly(value: string | null | undefined): string {
  if (!value) return '—';
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(value);
  if (!match) return value;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  return `${day} ${MONTHS_ID[month - 1] ?? match[2]} ${year}`;
}

/** Format a timestamp in the given IANA timezone (default Asia/Jakarta). */
export function formatDateTime(value: string | null | undefined, timeZone = 'Asia/Jakarta'): string {
  if (!value) return '—';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  try {
    const parts = new Intl.DateTimeFormat('id-ID', {
      timeZone,
      day: 'numeric',
      month: 'short',
      year: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
      hour12: false
    }).formatToParts(date);
    const map: Record<string, string> = {};
    for (const part of parts) map[part.type] = part.value;
    return `${map.day} ${map.month} ${map.year}, ${map.hour}.${map.minute}`;
  } catch {
    return date.toISOString();
  }
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined) return '—';
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toLocaleString('id-ID', { maximumFractionDigits: digits })} ${units[unit]}`;
}

/** Format a decimal price string without floating point in the amount itself. */
export function formatPrice(price: string | null | undefined, currency = 'IDR'): string {
  if (!price) return '—';
  const match = /^(\d+)(?:\.(\d{1,2}))?$/.exec(price.trim());
  if (!match) return `${currency} ${price}`;
  const whole = match[1];
  const fraction = match[2];
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, '.');
  const amount = fraction ? `${grouped},${fraction.padEnd(2, '0')}` : grouped;
  return `${currency} ${amount}`;
}

/** Tanggal kalender di zona waktu perangkat; `toISOString` bisa mundur satu hari. */
export function localDateOnly(date: Date): string {
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** HTML `datetime` attribute value for a calendar date. */
export function dateInputValue(value: string | null | undefined): string {
  if (!value) return '';
  return value.slice(0, 10);
}

export function formatDaysRemaining(days: number | null | undefined): string {
  if (days === null || days === undefined) return 'Tanggal berakhir belum diketahui';
  if (days === 0) return 'Berakhir hari ini';
  if (days === 1) return 'Tersisa 1 hari';
  if (days > 1) return `Tersisa ${days} hari`;
  if (days === -1) return 'Lewat 1 hari';
  return `Lewat ${Math.abs(days)} hari`;
}

export function formatOffset(offsetDays: number): string {
  if (offsetDays === 0) return 'Pada hari berakhir';
  return `${offsetDays} hari sebelum berakhir`;
}

/** Convert an API timestamp into a `YYYY-MM-DD` date in a timezone (for min/max). */
export function todayInTimeZone(timeZone = 'Asia/Jakarta'): string {
  try {
    const parts = new Intl.DateTimeFormat('en-CA', {
      timeZone,
      year: 'numeric',
      month: '2-digit',
      day: '2-digit'
    }).formatToParts(new Date());
    const map: Record<string, string> = {};
    for (const part of parts) map[part.type] = part.value;
    return `${map.year}-${map.month}-${map.day}`;
  } catch {
    return new Date().toISOString().slice(0, 10);
  }
}

export function shortId(id: string): string {
  return id.slice(0, 8);
}
