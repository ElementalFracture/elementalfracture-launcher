import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from "react";
import * as rust from "@/lib/rust";
import type {
  DiscordLoginStart,
  Settings,
  LoginResult,
  ProtonOption,
  WrapperOption,
} from "@/lib/rust";
import { isWindows } from "@/lib/platform";

interface SettingsContextValue {
  settings: Settings | null;
  wrappers: WrapperOption[];
  /** Proton builds the wrapper can run on, for the picker under it. */
  protons: ProtonOption[];
  refreshSettings: () => Promise<Settings | null>;
  saveSettings: (next: Settings) => Promise<void>;
  resetSettings: () => Promise<Settings>;
  loginEmail: (email: string, password: string) => Promise<LoginResult>;
  /** Step one of the Discord sign-in: the nonce to poll and the URL to open. */
  discordLoginStart: () => Promise<DiscordLoginStart>;
  /** One poll; `null` while the browser step is unfinished. A result is stored. */
  discordLoginPoll: (nonce: string) => Promise<LoginResult | null>;
  logout: () => Promise<void>;
  refreshAccount: () => Promise<void>;
  loadWrappers: () => Promise<WrapperOption[]>;
}

const SettingsContext = createContext<SettingsContextValue | null>(null);

export function SettingsProvider({ children }: { children: ReactNode }) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [wrappers, setWrappers] = useState<WrapperOption[]>([]);
  const [protons, setProtons] = useState<ProtonOption[]>([]);

  const loadWrappers = useCallback(async () => {
    try {
      const w = await rust.detectWrappers();
      setWrappers(w);
      return w;
    } catch {
      setWrappers([]);
      return [];
    }
  }, []);

  const loadProtons = useCallback(async () => {
    try {
      setProtons(await rust.detectProtons());
    } catch {
      setProtons([]);
    }
  }, []);

  /* Re-read what the backend has on disk. Needed after any command that
     writes settings itself (download_game sets game_path), or the form here
     would keep — and re-save — the stale value. */
  const refreshSettings = useCallback(async () => {
    try {
      const s = await rust.getSettings();
      setSettings(s);
      return s;
    } catch {
      return null;
    }
  }, []);

  const saveSettings = useCallback(async (next: Settings) => {
    await rust.saveSettings(next);
    setSettings(next);
  }, []);

  const resetSettings = useCallback(async () => {
    const s = await rust.resetSettings();
    setSettings(s);
    return s;
  }, []);

  const loginEmail = useCallback(async (email: string, password: string) => {
    const res = await rust.loginEmail(email, password);
    setSettings(await rust.getSettings());
    return res;
  }, []);

  const discordLoginStart = useCallback(() => rust.discordLoginStart(), []);

  const discordLoginPoll = useCallback(async (nonce: string) => {
    const res = await rust.discordLoginPoll(nonce);
    if (res) {
      setSettings(await rust.getSettings());
    }
    return res;
  }, []);

  const logout = useCallback(async () => {
    await rust.logout();
    setSettings(await rust.getSettings());
  }, []);

  /* Re-validate the stored session every minute so a badge granted while the
     launcher is open (Tester, say) turns up without a restart — that's what
     makes the Test Build channel appear. Only a successful answer writes:
     refreshAccount returns null on a network blip, and the roles already on
     disk stay as they are rather than being cleared by a bad connection. */
  const refreshAccount = useCallback(async () => {
    try {
      if (await rust.refreshAccount()) {
        setSettings(await rust.getSettings());
      }
    } catch (e) {
      console.error(e);
    }
  }, []);

  useEffect(() => {
    (async () => {
      const initial = await rust.getSettings();
      setSettings(initial);
      if (!isWindows) {
        loadWrappers();
        loadProtons();
      }
      // Refresh avatar/roles right away so a change made after last sign-in shows
      // immediately on launch — don't make the user wait for the first 60s tick.
      refreshAccount();
    })();
    const id = setInterval(refreshAccount, 60_000);
    return () => clearInterval(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const value: SettingsContextValue = {
    settings,
    wrappers,
    protons,
    refreshSettings,
    saveSettings,
    resetSettings,
    loginEmail,
    discordLoginStart,
    discordLoginPoll,
    logout,
    refreshAccount,
    loadWrappers,
  };

  return (
    <SettingsContext.Provider value={value}>
      {children}
    </SettingsContext.Provider>
  );
}

export function useSettings() {
  const ctx = useContext(SettingsContext);
  if (!ctx) {
    throw new Error("useSettings must be used within a SettingsProvider");
  }
  return ctx;
}
