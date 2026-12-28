import { useFocusEffect } from 'expo-router';
import { useCallback, useState } from 'react';
import { api, ApiError, type Options } from './api';
import { useSession, useToken } from './session';

/** Membaca `path` setiap kali layar dibuka. Data lama tetap tampil selama memuat ulang. */
export function useApi<T>(path: string) {
  const token = useToken();
  const { signOut } = useSession();
  const [result, setResult] = useState<{ path: string; data: T }>();
  const [error, setError] = useState('');
  const [refreshing, setRefreshing] = useState(false);

  const load = async (signal?: AbortSignal) => {
    try {
      const data = await api<T>(path, { token, signal });
      if (signal?.aborted) return;
      setResult({ path, data });
      setError('');
    } catch (cause) {
      if (signal?.aborted) return;
      if (cause instanceof ApiError && cause.status === 401) await signOut('expired');
      else setError((cause as Error).message);
    }
  };

  useFocusEffect(
    useCallback(() => {
      const controller = new AbortController();
      load(controller.signal);
      return () => controller.abort();
    }, [path, token])
  );

  const refresh = async () => {
    setRefreshing(true);
    await load();
    setRefreshing(false);
  };

  return { data: result?.path === path ? result.data : undefined, error, refreshing, refresh, reload: () => load() };
}

/** Mengirim perubahan. Galat tetap dilempar agar formulir bisa menampilkannya. */
export function useSend() {
  const token = useToken();
  const { signOut } = useSession();
  return async <T>(path: string, options: Options): Promise<T> => {
    try {
      return await api<T>(path, { ...options, token });
    } catch (cause) {
      if (cause instanceof ApiError && cause.status === 401) await signOut('expired');
      throw cause;
    }
  };
}

/** Keadaan satu formulir: sedang mengirim, pesan gagal, dan pesan per kolom. */
export function useSubmit() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [fields, setFields] = useState<Record<string, string>>({});

  const submit = async (action: () => Promise<void>) => {
    setBusy(true);
    setError('');
    setFields({});
    try {
      await action();
    } catch (cause) {
      setError((cause as Error).message);
      if (cause instanceof ApiError) setFields(cause.fields);
    }
    setBusy(false);
  };
  return { busy, error, fields, submit };
}
