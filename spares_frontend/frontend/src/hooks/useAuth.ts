import { useMemo } from "react";

import { getCredentials, logout as endSession } from "../api/client";
import { appPath } from "../demo";
import type { Credentials } from "../types/spares";

export function useAuth(): {
  credentials: Credentials | null;
  logout: () => void;
} {
  const credentials = useMemo<Credentials | null>(() => {
    try {
      return getCredentials();
    } catch {
      return null;
    }
  }, []);

  function logout() {
    void endSession().then(() => window.location.replace(appPath("/login")));
  }

  return { credentials, logout };
}
