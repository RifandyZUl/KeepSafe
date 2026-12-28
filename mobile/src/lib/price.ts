import { formatPrice } from '#lib/format';

/** Lebih ringkas daripada di web: `Rp 2.800.000`, tanpa sen yang nol. */
export function shortPrice(price: string, currency: string): string {
  return formatPrice(price, currency).replace(/,00$/, '').replace(/^IDR /, 'Rp ');
}
