import { useEffect, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/shadcn/button";
import { Input } from "@/components/shadcn/input";
import { useSettings } from "@/context/SettingsContext";
import type { LoginResult } from "@/lib/rust";
import { openLink } from "@/lib/links";
import { URLS } from "@/lib/urls";
import { errorText } from "@/i18n/errors";
import { _ } from "@/i18n";
import "./Dialog.css";

/* The Discord mark (Font Awesome Free, the same glyph the footer's Discord
   link uses), inline so the button needs no asset and takes the text colour. */
const DISCORD_MARK =
  "M524.5 133.8C524.3 133.5 524.1 133.2 523.7 133.1C485.6 115.6 445.3 103.1 404 96C403.6 95.9 403.2 96 402.9 96.1C402.6 96.2 402.3 96.5 402.1 96.9C396.6 106.8 391.6 117.1 387.2 127.5C342.6 120.7 297.3 120.7 252.8 127.5C248.3 117 243.3 106.8 237.7 96.9C237.5 96.6 237.2 96.3 236.9 96.1C236.6 95.9 236.2 95.9 235.8 95.9C194.5 103 154.2 115.5 116.1 133C115.8 133.1 115.5 133.4 115.3 133.7C39.1 247.5 18.2 358.6 28.4 468.2C28.4 468.5 28.5 468.7 28.6 469C28.7 469.3 28.9 469.4 29.1 469.6C73.5 502.5 123.1 527.6 175.9 543.8C176.3 543.9 176.7 543.9 177 543.8C177.3 543.7 177.7 543.4 177.9 543.1C189.2 527.7 199.3 511.3 207.9 494.3C208 494.1 208.1 493.8 208.1 493.5C208.1 493.2 208.1 493 208 492.7C207.9 492.4 207.8 492.2 207.6 492.1C207.4 492 207.2 491.8 206.9 491.7C191.1 485.6 175.7 478.3 161 469.8C160.7 469.6 160.5 469.4 160.3 469.2C160.1 469 160 468.6 160 468.3C160 468 160 467.7 160.2 467.4C160.4 467.1 160.5 466.9 160.8 466.7C163.9 464.4 167 462 169.9 459.6C170.2 459.4 170.5 459.2 170.8 459.2C171.1 459.2 171.5 459.2 171.8 459.3C268 503.2 372.2 503.2 467.3 459.3C467.6 459.2 468 459.1 468.3 459.1C468.6 459.1 469 459.3 469.2 459.5C472.1 461.9 475.2 464.4 478.3 466.7C478.5 466.9 478.7 467.1 478.9 467.4C479.1 467.7 479.1 468 479.1 468.3C479.1 468.6 479 468.9 478.8 469.2C478.6 469.5 478.4 469.7 478.2 469.8C463.5 478.4 448.2 485.7 432.3 491.6C432.1 491.7 431.8 491.8 431.6 492C431.4 492.2 431.3 492.4 431.2 492.7C431.1 493 431.1 493.2 431.1 493.5C431.1 493.8 431.2 494 431.3 494.3C440.1 511.3 450.1 527.6 461.3 543.1C461.5 543.4 461.9 543.7 462.2 543.8C462.5 543.9 463 543.9 463.3 543.8C516.2 527.6 565.9 502.5 610.4 469.6C610.6 469.4 610.8 469.2 610.9 469C611 468.8 611.1 468.5 611.1 468.2C623.4 341.4 590.6 231.3 524.2 133.7zM222.5 401.5C193.5 401.5 169.7 374.9 169.7 342.3C169.7 309.7 193.1 283.1 222.5 283.1C252.2 283.1 275.8 309.9 275.3 342.3C275.3 375 251.9 401.5 222.5 401.5zM417.9 401.5C388.9 401.5 365.1 374.9 365.1 342.3C365.1 309.7 388.5 283.1 417.9 283.1C447.6 283.1 471.2 309.9 470.7 342.3C470.7 375 447.5 401.5 417.9 401.5z";

/** How often the launcher asks whether the browser step has finished. */
const DISCORD_POLL_MS = 2000;

export function SignInForm({
  onSignedIn,
  actions,
}: {
  onSignedIn: (res: LoginResult) => void;
  actions?: ReactNode;
}) {
  const { loginEmail, discordLoginStart, discordLoginPoll } = useSettings();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  /* True from the click on Discord until the browser step ends one way or
     another; the email form is held still for the whole of it. */
  const [waiting, setWaiting] = useState(false);
  /* Which Discord attempt is current. Cancelling, unmounting and starting
     again all bump it, and a loop that finds it has moved on just stops. */
  const attempt = useRef(0);
  useEffect(() => () => void attempt.current++, []);

  const signIn = async () => {
    if (!email.trim() || !password) {
      setError(_("errors.enterEmailAndPassword"));
      return;
    }
    setBusy(true);
    setError("");
    let res: LoginResult;
    try {
      res = await loginEmail(email.trim(), password);
    } catch (e) {
      setError(errorText(e));
      return;
    } finally {
      setBusy(false);
    }
    // Outside the try on purpose: what the caller does next — closing a dialog,
    // moving to another step — must not be caught and read as a bad password.
    onSignedIn(res);
  };

  const signInWithDiscord = async () => {
    const mine = ++attempt.current;
    const current = () => attempt.current === mine;
    setBusy(true);
    setError("");
    let start;
    try {
      start = await discordLoginStart();
    } catch (e) {
      if (current()) {
        setError(errorText(e));
      }
      return;
    } finally {
      if (current()) {
        setBusy(false);
      }
    }
    if (!current()) {
      return;
    }
    openLink(start.url);
    setWaiting(true);

    const deadline = Date.now() + start.expires_in * 1000;
    let res: LoginResult | null = null;
    while (!res) {
      await new Promise((r) => setTimeout(r, DISCORD_POLL_MS));
      if (!current()) {
        return;
      }
      if (Date.now() >= deadline) {
        setWaiting(false);
        setError(_("errors.discordSignInExpired"));
        return;
      }
      try {
        res = await discordLoginPoll(start.nonce);
      } catch (e) {
        if (current()) {
          setWaiting(false);
          setError(errorText(e));
        }
        return;
      }
      if (!current()) {
        return;
      }
    }
    setWaiting(false);
    // Outside the try for the same reason as the email path above.
    onSignedIn(res);
  };

  const cancelDiscord = () => {
    attempt.current++;
    setWaiting(false);
    setBusy(false);
  };

  /* Typing is the answer to the last failure, so the message goes as soon as
     the thing it complained about changes. */
  const edit = (set: (v: string) => void) => (v: string) => {
    set(v);
    setError("");
  };

  return (
    <>
      <h2>{_("account.title")}</h2>
      <p className="muted">{_("account.sub")}</p>
      <Input
        type="email"
        placeholder={_("account.email")}
        autoComplete="username"
        disabled={waiting}
        value={email}
        onChange={(e) => edit(setEmail)(e.target.value)}
        onKeyDown={(e) => e.key === "Enter" && signIn()}
      />
      <Input
        type="password"
        placeholder={_("account.password")}
        autoComplete="current-password"
        disabled={waiting}
        value={password}
        onChange={(e) => edit(setPassword)(e.target.value)}
        onKeyDown={(e) => e.key === "Enter" && signIn()}
      />
      <p className="wizard-tooltip">
        <a onClick={() => openLink(URLS.reset)}>{_("account.forgot")}</a>
      </p>
      <div className="wizard-actions stacked">
        <Button disabled={busy || waiting} onClick={signIn}>
          {busy ? _("account.signingIn") : _("account.signIn")}
        </Button>
        <Button
          variant="secondary"
          disabled={busy || waiting}
          onClick={() => openLink(URLS.register)}
        >
          {_("account.createOne")}
        </Button>
      </div>
      <div className="signin-or" role="separator">
        <span>{_("account.or")}</span>
      </div>
      {waiting ? (
        <div className="wizard-actions stacked">
          <p className="wizard-result">{_("account.discordWaiting")}</p>
          <Button variant="secondary" onClick={cancelDiscord}>
            {_("account.cancel")}
          </Button>
        </div>
      ) : (
        <Button
          className="discord-button"
          disabled={busy}
          onClick={signInWithDiscord}
        >
          <svg viewBox="0 0 640 640" aria-hidden="true">
            <path d={DISCORD_MARK} />
          </svg>
          {_("account.discord")}
        </Button>
      )}
      {error && <p className="wizard-result wizard-error">{error}</p>}
      <p className="wizard-tooltip">
        <span className="tooltip-phrase">
          {_("account.needHelp")}
          <a onClick={() => openLink(URLS.quickStart)}>
            {_("account.quickStart")}
          </a>
        </span>
      </p>
      {actions && <div className="wizard-actions stacked">{actions}</div>}
    </>
  );
}
