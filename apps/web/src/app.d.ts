import type { UserView } from '#lib/types';

declare global {
  namespace App {
    interface Locals {
      /** Present only for authenticated `/app` requests, verified server-side. */
      user: UserView | null;
      /** `Set-Cookie` headers returned by the API that must reach the browser. */
      pendingCookies: string[];
    }
  }
}

export {};
