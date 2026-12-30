import * as SecureStore from 'expo-secure-store';
import { createContext, use, useEffect, useState, type ReactNode } from 'react';
import type { UserView } from '#lib/types';
import { api, SERVER_URL, type TokenResponse } from './api';

const KEY = 'session';

interface Session {
  token: string;
  user: UserView;
  /** Token hanya boleh dikirim ke server yang menerbitkannya. */
  server: string;
}

interface SessionValue {
  /** `undefined` selama penyimpanan perangkat dibaca. */
  session: Session | null | undefined;
  signIn(email: string, password: string, code?: string): Promise<void>;
  /** `expired`: server sudah menolak token, jadi tidak perlu dicabut. */
  signOut(reason?: 'expired'): Promise<void>;
  expired: boolean;
}

const SessionContext = createContext<SessionValue | null>(null);

export function useSession(): SessionValue {
  const value = use(SessionContext);
  if (!value) throw new Error('SessionProvider belum dipasang');
  return value;
}

/** Sesi untuk layar di balik login. */
export function useToken(): string {
  return useSession().session?.token ?? '';
}

export function SessionProvider({ children }: { children: ReactNode }) {
  const [session, setSession] = useState<Session | null>();
  const [expired, setExpired] = useState(false);

  useEffect(() => {
    SecureStore.getItemAsync(KEY)
      .then((raw) => {
        const saved: Session | null = raw ? JSON.parse(raw) : null;
        setSession(saved?.server === SERVER_URL ? saved : null);
      })
      .catch(() => setSession(null));
  }, []);

  async function signIn(email: string, password: string, code?: string) {
    const { token, user } = await api<TokenResponse>('/auth/token', { json: { email, password, code } });
    const next = { token, user, server: SERVER_URL };
    await SecureStore.setItemAsync(KEY, JSON.stringify(next));
    setExpired(false);
    setSession(next);
  }

  async function signOut(reason?: 'expired') {
    const token = session?.token;
    await SecureStore.deleteItemAsync(KEY);
    setExpired(reason === 'expired');
    setSession(null);
    // Perangkat tetap keluar walau server sedang tidak terjangkau.
    if (token && !reason) await api('/auth/logout', { token, json: {} }).catch(() => {});
  }

  return <SessionContext value={{ session, signIn, signOut, expired }}>{children}</SessionContext>;
}
