import type { WarrantyView } from '#lib/types';

/** The warranty the card speaks for: ending soonest, else the last one that ended. */
export function mainWarranty(warranties: WarrantyView[]): WarrantyView | undefined {
  const rank = ({ days_remaining: days }: WarrantyView) =>
    days === null ? Infinity : days >= 0 ? days : 1e9 - days;
  // Bukan `toSorted`: mesin JavaScript di aplikasi mobile (Hermes) belum punya.
  return [...warranties].sort((a, b) => (rank(a) < rank(b) ? -1 : rank(a) > rank(b) ? 1 : 0))[0];
}
