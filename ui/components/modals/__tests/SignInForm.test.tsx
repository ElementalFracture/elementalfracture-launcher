import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { SignInForm } from "../SignInForm";
import { SettingsProvider } from "@/context/SettingsContext";
import { setLocale, _ } from "@/i18n";
import { makeSettings } from "@/test/fixtures";

const commands = vi.hoisted(() => ({
  getSettings: vi.fn(),
  detectWrappers: vi.fn(),
  refreshAccount: vi.fn(),
  loginEmail: vi.fn(),
  discordLoginStart: vi.fn(),
  discordLoginPoll: vi.fn(),
}));

vi.mock("@/generated/bindings", () => ({ commands }));
const links = vi.hoisted(() => ({ openLink: vi.fn() }));
vi.mock("@/lib/links", () => links);

const START = {
  nonce: "ab12",
  url: "https://elefrac.com/login/?launcher=ab12",
  expires_in: 600,
};
const SIGNED_IN = {
  username: "Vex",
  is_staff: false,
  is_dev: false,
  is_tester: false,
};

const Providers = ({ children }: { children: ReactNode }) => (
  <SettingsProvider>{children}</SettingsProvider>
);

/* Fake timers drive the 2 s poll; every await inside the loop is a resolved
   mock, so flushing timers with the async variant settles one round. */
const tick = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

const renderForm = (onSignedIn = vi.fn()) => {
  render(<SignInForm onSignedIn={onSignedIn} />, { wrapper: Providers });
  return onSignedIn;
};

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers();
  setLocale("en");
  commands.getSettings.mockResolvedValue(makeSettings());
  commands.detectWrappers.mockResolvedValue([]);
  commands.refreshAccount.mockResolvedValue({ status: "ok", data: null });
  commands.discordLoginStart.mockResolvedValue({ status: "ok", data: START });
});

afterEach(() => vi.useRealTimers());

const clickDiscord = async () => {
  fireEvent.click(screen.getByText(_("account.discord")));
  await tick(0);
};

describe("Sign in with Discord", () => {
  it("renders the button under the email form", () => {
    renderForm();
    expect(screen.getByText(_("account.or"))).toBeTruthy();
    expect(screen.getByText(_("account.discord"))).toBeTruthy();
  });

  it("starts, opens the browser and shows the waiting line", async () => {
    commands.discordLoginPoll.mockResolvedValue({ status: "ok", data: null });
    renderForm();
    await clickDiscord();

    expect(commands.discordLoginStart).toHaveBeenCalledTimes(1);
    expect(links.openLink).toHaveBeenCalledWith(START.url);
    expect(screen.getByText(_("account.discordWaiting"))).toBeTruthy();
    expect(screen.getByText(_("account.cancel"))).toBeTruthy();
  });

  it("signs in when a poll returns the account", async () => {
    commands.discordLoginPoll
      .mockResolvedValueOnce({ status: "ok", data: null })
      .mockResolvedValueOnce({ status: "ok", data: SIGNED_IN });
    const onSignedIn = renderForm();
    await clickDiscord();

    await tick(2000);
    expect(onSignedIn).not.toHaveBeenCalled();
    await tick(2000);

    expect(commands.discordLoginPoll).toHaveBeenCalledWith("ab12");
    expect(onSignedIn).toHaveBeenCalledWith(SIGNED_IN);
  });

  it("stops polling when cancelled", async () => {
    commands.discordLoginPoll.mockResolvedValue({ status: "ok", data: null });
    renderForm();
    await clickDiscord();
    await tick(2000);
    expect(commands.discordLoginPoll).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByText(_("account.cancel")));
    await tick(10_000);

    expect(commands.discordLoginPoll).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(_("account.discordWaiting"))).toBeNull();
    expect(screen.getByText(_("account.discord"))).toBeTruthy();
  });

  it("shows the expired text when the nonce runs out", async () => {
    commands.discordLoginStart.mockResolvedValue({
      status: "ok",
      data: { ...START, expires_in: 4 },
    });
    commands.discordLoginPoll.mockResolvedValue({ status: "ok", data: null });
    const onSignedIn = renderForm();
    await clickDiscord();
    await tick(6000);

    expect(screen.getByText(_("errors.discordSignInExpired"))).toBeTruthy();
    expect(onSignedIn).not.toHaveBeenCalled();
  });

  it("shows a refusal from a poll in the error slot", async () => {
    commands.discordLoginPoll.mockResolvedValue({
      status: "error",
      error: { code: "discordSignInExpired", params: {} },
    });
    renderForm();
    await clickDiscord();
    await tick(2000);

    expect(screen.getByText(_("errors.discordSignInExpired"))).toBeTruthy();
    expect(screen.queryByText(_("account.discordWaiting"))).toBeNull();
  });
});
