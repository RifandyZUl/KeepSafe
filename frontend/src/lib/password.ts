const TOO_SHORT = 'Kata sandi minimal 15 karakter. Gunakan frasa yang mudah Anda ingat.';
const MISMATCH = 'Konfirmasi kata sandi tidak sama.';

/** Form errors for a new password, keyed by field. The API checks it again. */
export function newPasswordErrors(field: string, value: string, confirmation: string): Record<string, string> {
  const errors: Record<string, string> = {};
  if (value.length < 15) errors[field] = TOO_SHORT;
  if (value !== confirmation) errors.confirm_password = MISMATCH;
  return errors;
}
