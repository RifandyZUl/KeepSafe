import { describe, expect, it } from 'vitest';
import { fileProblem } from './upload';

describe('fileProblem', () => {
  it('menerima tipe yang didukung tanpa peduli huruf besar', () => {
    expect(fileProblem({ name: 'Nota.PDF', size: 10 })).toBeNull();
    expect(fileProblem({ name: 'foto.jpeg', size: 15 * 1024 * 1024 })).toBeNull();
  });

  it('menolak tipe lain, berkas kosong, dan berkas terlalu besar', () => {
    expect(fileProblem({ name: 'nota.pdf.exe', size: 10 })).toContain('PDF, JPG, atau PNG');
    expect(fileProblem({ name: 'nota.pdf', size: 0 })).toContain('kosong');
    expect(fileProblem({ name: 'nota.pdf', size: 15 * 1024 * 1024 + 1 })).toContain('15 MiB');
  });
});
