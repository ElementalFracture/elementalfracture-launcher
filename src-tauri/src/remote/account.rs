//! Signing in, and keeping the cached identity honest.

use super::client;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::settings;
use serde::Serialize;

#[derive(Serialize, specta::Type)]
pub struct LoginResult {
    pub username: Option<String>,
    pub is_staff: bool,
    pub is_dev: bool,
    pub is_tester: bool,
}

/// The account behind a live session, as the portal reports it.
#[derive(Debug, Serialize, specta::Type)]
pub struct Account {
    pub username: String,
    pub is_staff: bool,
    pub is_dev: bool,
    pub is_tester: bool,
}

/// The role flags out of an `/auth` body. Older auth servers don't send
/// `is_tester` yet — absent reads as false rather than as a refusal.
fn read_account(body: &serde_json::Value, username: &str) -> Account {
    let flag = |key: &str| body.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    Account {
        username: username.to_string(),
        is_staff: flag("is_staff"),
        is_dev: flag("is_dev"),
        is_tester: flag("is_tester"),
    }
}

/// Re-validate the stored session and refresh the cached role flags, so a
/// freshly granted staff/dev/tester badge shows up without a restart, and an
/// expired session flips the account pill to "session expired" instead of
/// showing a signed-in name that no longer works.
///
/// Three outcomes: a live session refreshes the roles (returns the account); an
/// explicit `{"ok": false}` clears the cached identity so the pill prompts a new
/// sign-in (returns the emptied account); anything else (a network blip or a
/// malformed reply) is transient and leaves everything on disk untouched
/// (returns `None`) — a blip must never cost someone their badge.
#[tauri::command]
#[specta::specta]
pub async fn refresh_account(app: tauri::AppHandle) -> AppResult<Option<Account>> {
    let s = settings::load(&app);
    let token = s.auth_token.trim().to_string();
    if token.is_empty() {
        return Ok(None);
    }

    let resp = match client()?
        .post(s.auth_url.trim())
        .json(&serde_json::json!({ "token": token }))
        .send()
        .await
    {
        Ok(r) => r,
        // Network failure: don't touch the stored roles, just report no refresh.
        Err(_) => return Ok(None),
    };

    let body: serde_json::Value = resp.json().await.unwrap_or_default();
    match body.get("ok").and_then(|v| v.as_bool()) {
        Some(true) => {
            if let Some(username) = body.get("username").and_then(|v| v.as_str()) {
                let account = read_account(&body, username);
                // Avatar + Discord are only updated when /auth actually returns them
                // (an older sidecar omits them), so an out-of-band change shows up on
                // the 60s refresh without a re-login, and a blip never clears them.
                let avatar = body.get("avatar").and_then(|v| v.as_str()).map(str::to_string);
                let discord_id = body.get("discord_id").and_then(|v| v.as_str()).map(str::to_string);
                let discord_avatar = body.get("discord_avatar").and_then(|v| v.as_str()).map(str::to_string);
                settings::mutate(&app, |s| {
                    s.username = account.username.clone();
                    s.is_staff = account.is_staff;
                    s.is_dev = account.is_dev;
                    s.is_tester = account.is_tester;
                    if let Some(a) = &avatar { s.avatar = a.clone(); }
                    if let Some(d) = &discord_id { s.discord_id = d.clone(); }
                    if let Some(d) = &discord_avatar { s.discord_avatar = d.clone(); }
                })?;
                return Ok(Some(account));
            }
            Ok(None)
        }
        // The auth server explicitly rejected the stored session (expired or revoked).
        // Clear the cached identity so the account pill flips to a "session expired,
        // sign in again" prompt; keep the session key itself so the pill can tell
        // "expired" apart from "never signed in". Return the now-empty account (not None) so the
        // UI re-reads and reflects the change. A missing `ok` (malformed reply or a
        // hiccup) is treated as transient and left alone, like a network blip.
        Some(false) => {
            settings::mutate(&app, |s| {
                s.username.clear();
                s.spellbreak_id.clear();
                s.avatar.clear();
                s.discord_id.clear();
                s.discord_avatar.clear();
                s.is_staff = false;
                s.is_dev = false;
                s.is_tester = false;
            })?;
            Ok(Some(Account {
                username: String::new(),
                is_staff: false,
                is_dev: false,
                is_tester: false,
            }))
        }
        None => Ok(None),
    }
}

/// Classify a `{"error":"banned", ...}` body into the suspension code that
/// fits it, carrying the parts the sentence needs. `ends` (a human date) or a
/// non-null `expires_at` marks a timed suspension; both null means permanent.
/// A meaningful `reason` (non-empty and not the literal "banned") rides along
/// for the catalogue to append; the UI leaves it off when it isn't there.
fn suspension_error(body: &serde_json::Value) -> AppError {
    let ends = body.get("ends").and_then(|v| v.as_str()).unwrap_or("").trim();
    let has_expiry =
        !ends.is_empty() || body.get("expires_at").and_then(|v| v.as_i64()).is_some();

    // A timestamp with no human date reads as "suspended", not "until when" —
    // there is no date to put in that sentence.
    let mut err = if has_expiry && !ends.is_empty() {
        AppError::new(ErrorCode::AccountSuspendedUntil).with("ends", ends)
    } else {
        AppError::new(ErrorCode::AccountSuspended).with("permanent", !has_expiry)
    };

    let reason = body.get("reason").and_then(|v| v.as_str()).unwrap_or("").trim();
    if !reason.is_empty() && !reason.eq_ignore_ascii_case("banned") {
        err = err.with("reason", reason);
    }
    err
}

/// The sign-in endpoint: `login_url`, or the auth URL's origin plus `/login`
/// when it was blanked. Shared by the email and Discord sign-ins.
fn login_endpoint(s: &settings::Settings) -> AppResult<String> {
    let u = s.login_url.trim();
    if !u.is_empty() {
        return Ok(u.to_string());
    }
    // Derive from the auth URL's origin if login_url was blanked.
    match s.auth_url.trim().strip_suffix("/auth") {
        Some(base) => Ok(format!("{base}/login")),
        None => Err(AppError::new(ErrorCode::SignInNotConfigured)),
    }
}

/// Email/password sign-in (the same account the website uses). POSTs to the
/// public `/login` endpoint (no shared key: the launcher is a client), which
/// exchanges the credentials for a session key + profile. On success the
/// session key, username, avatar and roles are stored, so play, the friend
/// list and the account pill all work off that stored session. Returns
/// Err(message) on any auth failure so the modal can show it without saving
/// or closing.
#[tauri::command]
#[specta::specta]
pub async fn login_email(
    app: tauri::AppHandle,
    email: String,
    password: String,
) -> AppResult<LoginResult> {
    let email = email.trim().to_string();
    if email.is_empty() || password.is_empty() {
        return Err(AppError::new(ErrorCode::EnterEmailAndPassword));
    }

    let url = login_endpoint(&settings::load(&app))?;

    let resp = client()?
        .post(&url)
        .json(&serde_json::json!({ "email": email, "password": password }))
        .send()
        .await
        .map_err(|e| AppError::detail(ErrorCode::SignInUnreachable, e))?;

    let body: serde_json::Value = resp.json().await.unwrap_or_default();
    finish_login(&app, &body)
}

/// Turn a `/login`-shaped reply into a stored session. An `ok: false` body is
/// mapped to the error it names; an `ok: true` body must carry a token, and
/// then the session key, username, avatar and roles are stored. Both the email
/// sign-in and the Discord sign-in end here, so a ban or a temporary password
/// reads the same whichever door was used.
fn finish_login(app: &tauri::AppHandle, body: &serde_json::Value) -> AppResult<LoginResult> {
    let account = login_account(body)?;
    let str_field = |k: &str| {
        body.get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let token = str_field("token");
    let spellbreak_id = str_field("spellbreak_id");
    let avatar = str_field("avatar");
    let discord_id = str_field("discord_id");
    let discord_avatar = str_field("discord_avatar");

    settings::mutate(app, |s| {
        s.auth_token = token.clone();
        s.username = account.username.clone();
        s.spellbreak_id = spellbreak_id.clone();
        s.avatar = avatar.clone();
        s.discord_id = discord_id.clone();
        s.discord_avatar = discord_avatar.clone();
        s.is_staff = account.is_staff;
        s.is_dev = account.is_dev;
        s.is_tester = account.is_tester;
    })?;

    Ok(LoginResult {
        username: Some(account.username),
        is_staff: account.is_staff,
        is_dev: account.is_dev,
        is_tester: account.is_tester,
    })
}

/// The body half of `finish_login`, with nothing stored: the error a refusal
/// maps to, or the account an accepted sign-in names. Kept apart so the
/// mapping can be tested without an app handle.
fn login_account(body: &serde_json::Value) -> AppResult<Account> {
    if body.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let err = body.get("error").and_then(|v| v.as_str()).unwrap_or("");
        // A ban carries richer fields (a human end date and a free-text reason),
        // so it gets its own message instead of the flat catch-all string.
        if err == "banned" {
            return Err(suspension_error(body));
        }
        return Err(AppError::new(match err {
            "invalid_credentials" => ErrorCode::WrongCredentials,
            "email_unverified" => ErrorCode::EmailUnverified,
            "rate_limited" => ErrorCode::RateLimited,
            "password_change_required" => ErrorCode::PasswordChangeRequired,
            "temp_password_expired" => ErrorCode::TempPasswordExpired,
            _ => ErrorCode::SignInFailed,
        }));
    }

    let token = body.get("token").and_then(|v| v.as_str()).unwrap_or("");
    if token.is_empty() {
        return Err(AppError::new(ErrorCode::SignInFailed));
    }
    let username = body.get("username").and_then(|v| v.as_str()).unwrap_or("");
    Ok(read_account(body, username))
}

/// What the browser step of a Discord sign-in needs: the one-time nonce the
/// launcher polls with, the website URL to open, and how long the nonce lives.
#[derive(Debug, Serialize, specta::Type)]
pub struct DiscordLoginStart {
    pub nonce: String,
    pub url: String,
    pub expires_in: u64,
}

/// Read the reply to `{"discord": "start"}`. The URL has to be https: it is
/// handed to the system browser, and a plain or odd scheme is a server fault,
/// not something to open.
fn read_discord_start(body: &serde_json::Value) -> AppResult<DiscordLoginStart> {
    if body.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        return Err(AppError::new(ErrorCode::SignInFailed));
    }
    let field = |k: &str| body.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let nonce = field("nonce");
    let url = field("url");
    if nonce.is_empty() || !url.starts_with("https://") {
        return Err(AppError::new(ErrorCode::SignInFailed));
    }
    Ok(DiscordLoginStart {
        nonce,
        url,
        expires_in: body.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(600),
    })
}

/// First half of "Sign in with Discord": ask the public `/login` endpoint for a
/// one-time nonce and the website URL that finishes it. The browser is not
/// opened here; the UI hands the URL to the same open-link path as every other
/// link, so the Steam and Deck handling lives in one place.
#[tauri::command]
#[specta::specta]
pub async fn discord_login_start(app: tauri::AppHandle) -> AppResult<DiscordLoginStart> {
    let url = login_endpoint(&settings::load(&app))?;
    let resp = client()?
        .post(&url)
        .json(&serde_json::json!({ "discord": "start" }))
        .send()
        .await
        .map_err(|e| AppError::detail(ErrorCode::SignInUnreachable, e))?;
    let body: serde_json::Value = resp.json().await.unwrap_or_default();
    read_discord_start(&body)
}

/// What one poll reply means: still waiting, timed out, or a finished sign-in
/// body (accepted or refused) to hand to `finish_login`.
#[derive(Debug, PartialEq, Eq)]
enum DiscordPoll {
    Pending,
    Expired,
    Done,
}

fn classify_poll(body: &serde_json::Value) -> DiscordPoll {
    if body.get("error").and_then(|v| v.as_str()) == Some("expired") {
        return DiscordPoll::Expired;
    }
    match body.get("status").and_then(|v| v.as_str()) {
        Some("pending") => DiscordPoll::Pending,
        Some("done") => DiscordPoll::Done,
        // A reply with neither is not a pending sign-in; let finish_login
        // name the failure instead of polling a broken server forever.
        _ => DiscordPoll::Done,
    }
}

/// Second half of "Sign in with Discord": one poll of the nonce. `None` means
/// the browser step isn't finished yet and the UI should ask again; a finished
/// sign-in is stored exactly like an email one, so a ban or a temporary
/// password maps to the same errors.
#[tauri::command]
#[specta::specta]
pub async fn discord_login_poll(
    app: tauri::AppHandle,
    nonce: String,
) -> AppResult<Option<LoginResult>> {
    let url = login_endpoint(&settings::load(&app))?;
    let resp = client()?
        .post(&url)
        .json(&serde_json::json!({ "discord": "poll", "nonce": nonce }))
        .send()
        .await
        .map_err(|e| AppError::detail(ErrorCode::SignInUnreachable, e))?;
    let body: serde_json::Value = resp.json().await.unwrap_or_default();
    match classify_poll(&body) {
        DiscordPoll::Pending => Ok(None),
        DiscordPoll::Expired => Err(AppError::new(ErrorCode::DiscordSignInExpired)),
        DiscordPoll::Done => finish_login(&app, &body).map(Some),
    }
}

/// Sign out: clear the stored identity (session, name, avatar, roles, Discord).
#[tauri::command]
#[specta::specta]
pub async fn logout(app: tauri::AppHandle) -> AppResult<()> {
    settings::mutate(&app, |s| {
        s.auth_token.clear();
        s.username.clear();
        s.spellbreak_id.clear();
        s.avatar.clear();
        s.discord_id.clear();
        s.discord_avatar.clear();
        s.is_staff = false;
        s.is_dev = false;
        s.is_tester = false;
    })?;
    Ok(())
}

#[cfg(test)]
#[path = "__tests/account.rs"]
mod tests;
