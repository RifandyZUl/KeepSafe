import { expect, it } from 'vitest';
import { newPasswordErrors } from './password';

it('reports short and mismatched new passwords on their own fields', () => {
  const valid = 'x'.repeat(15);
  expect(newPasswordErrors('new_password', valid, valid)).toEqual({});
  expect(Object.keys(newPasswordErrors('new_password', 'x'.repeat(14), valid))).toEqual([
    'new_password',
    'confirm_password'
  ]);
});
