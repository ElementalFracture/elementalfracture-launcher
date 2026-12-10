//! Tests for `remote/account.rs`.

use super::*;

/// An older auth server sends no `is_tester` at all. Absent has to read as
/// "not a tester", never as a refusal.
#[test]
fn missing_role_flags_read_as_false() {
    let body = serde_json::json!({ "ok": true, "is_staff": true });
    let account = read_account(&body, "vex");
    assert_eq!(account.username, "vex");
    assert!(account.is_staff);
    assert!(!account.is_dev);
    assert!(!account.is_tester);
}

#[test]
fn every_role_flag_is_read_off_the_body() {
    let body = serde_json::json!({ "is_staff": true, "is_dev": true, "is_tester": true });
    let account = read_account(&body, "vex");
    assert!(account.is_staff && account.is_dev && account.is_tester);
}

/// A human end date is what the sentence needs; without one there is
/// nothing to put in "suspended until …".
#[test]
fn a_timed_suspension_carries_its_end_date() {
    let err = suspension_error(&serde_json::json!({
        "error": "banned",
        "ends": "3 Sep 2026",
        "expires_at": 1_788_000_000i64,
    }));
    assert_eq!(err.code, ErrorCode::AccountSuspendedUntil);
    assert_eq!(err.params.get("ends").map(String::as_str), Some("3 Sep 2026"));
}

/// A timestamp with no human date still isn't permanent — it just can't be
/// put in a sentence, so it falls back to the plain code.
#[test]
fn an_expiry_with_no_date_is_suspended_but_not_permanent() {
    let err = suspension_error(&serde_json::json!({ "expires_at": 1_788_000_000i64 }));
    assert_eq!(err.code, ErrorCode::AccountSuspended);
    assert_eq!(err.params.get("permanent").map(String::as_str), Some("false"));
}

#[test]
fn no_expiry_at_all_is_permanent() {
    let err = suspension_error(&serde_json::json!({ "error": "banned" }));
    assert_eq!(err.code, ErrorCode::AccountSuspended);
    assert_eq!(err.params.get("permanent").map(String::as_str), Some("true"));
}

/// The catalogue appends the reason when there is one — and "banned" as a
/// reason for a ban says nothing, so it is left off.
#[test]
fn only_a_meaningful_reason_rides_along() {
    let with = suspension_error(&serde_json::json!({ "reason": "boosting" }));
    assert_eq!(with.params.get("reason").map(String::as_str), Some("boosting"));

    for noise in ["banned", "BANNED", "", "   "] {
        let err = suspension_error(&serde_json::json!({ "reason": noise }));
        assert!(!err.params.contains_key("reason"), "{noise:?}");
    }
}

/// An accepted sign-in names the account and its roles; the session key is
/// what makes it a sign-in at all.
#[test]
fn an_accepted_login_reads_the_account_off_the_body() {
    let account = login_account(&serde_json::json!({
        "ok": true,
        "token": "abc",
        "username": "vex",
        "is_dev": true,
    }))
    .unwrap();
    assert_eq!(account.username, "vex");
    assert!(account.is_dev && !account.is_staff && !account.is_tester);
}

#[test]
fn an_accepted_login_with_no_token_is_a_failure() {
    let err = login_account(&serde_json::json!({ "ok": true, "username": "vex" })).unwrap_err();
    assert_eq!(err.code, ErrorCode::SignInFailed);
}

#[test]
fn a_banned_login_maps_to_the_suspension_codes() {
    let err = login_account(&serde_json::json!({
        "ok": false,
        "error": "banned",
        "ends": "3 Sep 2026",
        "reason": "boosting",
    }))
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::AccountSuspendedUntil);
    assert_eq!(err.params.get("reason").map(String::as_str), Some("boosting"));
}

#[test]
fn a_refused_login_maps_each_error_to_its_code() {
    let code = |e: &str| {
        login_account(&serde_json::json!({ "ok": false, "error": e }))
            .unwrap_err()
            .code
    };
    assert_eq!(code("invalid_credentials"), ErrorCode::WrongCredentials);
    assert_eq!(code("password_change_required"), ErrorCode::PasswordChangeRequired);
    assert_eq!(code("rate_limited"), ErrorCode::RateLimited);
    assert_eq!(code("something_new"), ErrorCode::SignInFailed);
}

#[test]
fn a_discord_start_reply_gives_nonce_url_and_lifetime() {
    let start = read_discord_start(&serde_json::json!({
        "ok": true,
        "nonce": "ab12",
        "url": "https://elefrac.com/login/?launcher=ab12",
        "expires_in": 600,
    }))
    .unwrap();
    assert_eq!(start.nonce, "ab12");
    assert_eq!(start.url, "https://elefrac.com/login/?launcher=ab12");
    assert_eq!(start.expires_in, 600);
}

/// The URL goes to the system browser, so anything but https is refused.
#[test]
fn a_discord_start_reply_with_a_bad_url_or_refusal_fails() {
    for body in [
        serde_json::json!({ "ok": true, "nonce": "ab12", "url": "http://elefrac.com/x" }),
        serde_json::json!({ "ok": true, "nonce": "ab12", "url": "file:///etc/passwd" }),
        serde_json::json!({ "ok": true, "nonce": "", "url": "https://elefrac.com/x" }),
        serde_json::json!({ "ok": false, "error": "rate_limited" }),
    ] {
        assert_eq!(read_discord_start(&body).unwrap_err().code, ErrorCode::SignInFailed);
    }
}

#[test]
fn a_discord_poll_is_pending_done_or_expired() {
    use DiscordPoll::*;
    assert_eq!(classify_poll(&serde_json::json!({ "ok": true, "status": "pending" })), Pending);
    assert_eq!(classify_poll(&serde_json::json!({ "ok": true, "status": "done", "token": "t" })), Done);
    assert_eq!(classify_poll(&serde_json::json!({ "ok": false, "status": "done", "error": "banned" })), Done);
    assert_eq!(classify_poll(&serde_json::json!({ "ok": false, "error": "expired" })), Expired);
}
