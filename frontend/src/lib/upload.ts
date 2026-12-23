// Validasi dan pengiriman berkas dari peramban, dipakai semua formulir unggah.
import { formatBytes } from './format';
import type { ApiErrorBody } from './types';

/** Cermin batas 15 MiB di server; server tetap menegakkan batasnya sendiri. */
const MAX_UPLOAD_BYTES = 15 * 1024 * 1024;
const EXTENSIONS = ['.pdf', '.jpg', '.jpeg', '.png'];

export const UPLOAD_ACCEPT = [...EXTENSIONS, 'application/pdf', 'image/jpeg', 'image/png'].join(',');

/** Pesan galat bila berkas pasti ditolak server, atau `null`. */
export function fileProblem(file: Pick<File, 'name' | 'size'>): string | null {
  const name = file.name.toLowerCase();
  if (!EXTENSIONS.some((extension) => name.endsWith(extension))) {
    return 'Hanya berkas PDF, JPG, atau PNG yang dapat diunggah.';
  }
  if (file.size === 0) return 'Berkas kosong tidak dapat diunggah.';
  if (file.size > MAX_UPLOAD_BYTES) {
    return `Ukuran berkas ${formatBytes(file.size)} melebihi batas 15 MiB.`;
  }
  return null;
}

export interface UploadResponse {
  status: number;
  body: { error?: ApiErrorBody } | null;
}

/** Memakai XMLHttpRequest karena `fetch` tidak melaporkan progres unggahan. */
export function putFile(
  documentId: string,
  file: File,
  onProgress: (percent: number) => void
): Promise<UploadResponse> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open('PUT', `/api/v1/documents/${documentId}/content`);
    xhr.withCredentials = true;
    xhr.setRequestHeader('X-File-Name', encodeURIComponent(file.name));
    xhr.setRequestHeader('Content-Type', file.type || 'application/octet-stream');
    xhr.upload.onprogress = (event) => {
      if (event.lengthComputable && event.total > 0) {
        // Sisakan ruang untuk respons server sebelum mencapai 100%.
        onProgress(Math.min(99, Math.round((event.loaded / event.total) * 100)));
      }
    };
    xhr.onload = () => {
      let body: UploadResponse['body'] = null;
      try {
        body = JSON.parse(xhr.responseText);
      } catch {
        // Respons bukan JSON (mis. galat proxy): cukup andalkan status HTTP.
      }
      resolve({ status: xhr.status, body });
    };
    xhr.onerror = () => reject(new Error('network'));
    xhr.ontimeout = () => reject(new Error('network'));
    xhr.onabort = () => reject(new Error('abort'));
    xhr.send(file);
  });
}
