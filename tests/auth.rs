use app::models::User;
use laravel::http::client;
use laravel::mail;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_can_view_login_and_register_pages(app: Application) -> laravel::Result<()> {
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/login");

    app.get("/register")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/register");

    app.get("/.well-known/passkey-endpoints")
        .await
        .assert_ok()
        .assert_json(json!({
            "enroll": "/settings/security",
            "manage": "/settings/security",
        }));

    Ok(())
}

#[laravel::test]
async fn users_can_register_and_login_and_logout(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();

    let registered = app
        .post("/register")
        .form([
            ("name", "Elena Popescu"),
            ("email", "elena@example.com"),
            ("password", "secret-password-123"),
            ("password_confirmation", "secret-password-123"),
        ])
        .await;
    registered.assert_redirect_to("/topics");

    let user = User::first_where(User::email.eq("elena@example.com"))
        .await?
        .expect("registered user exists");
    assert!(user.username.is_some());

    app.post("/logout")
        .with_cookies_from(&registered)
        .await
        .assert_redirect_to("/");

    let logged_in = app
        .post("/login")
        .form([("email", "elena@example.com"), ("password", "secret-password-123")])
        .await;
    logged_in.assert_redirect_to("/topics");

    app.get("/settings/profile")
        .with_cookies_from(&logged_in)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn invalid_login_fails_validation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "wrong-password")])
        .await
        .assert_redirect();

    Ok(())
}

fn app_with_turnstile() -> laravel::Application {
    app::testing::configure()
        .with_envs([
            ("APP_URL", "http://localhost"),
            ("TURNSTILE_ENABLED", "true"),
            ("TURNSTILE_SITE_KEY", "test-site-key"),
            ("TURNSTILE_SECRET_KEY", "test-secret-key"),
        ])
        .create()
}

#[laravel::test(app = app_with_turnstile)]
async fn turnstile_blocks_registration_when_enabled_without_token(app: Application) -> laravel::Result<()> {
    app.post("/register")
        .form([
            ("name", "Turnstile User"),
            ("email", "turnstile@example.com"),
            ("password", "secret-password-123"),
            ("password_confirmation", "secret-password-123"),
        ])
        .await
        .assert_redirect();

    assert!(
        User::first_where(User::email.eq("turnstile@example.com"))
            .await?
            .is_none()
    );

    Ok(())
}

#[laravel::test(app = app_with_turnstile)]
async fn registration_retries_a_rejected_challenge_without_flashing_secrets(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let _http = client::fake().prevent_stray_requests().with(
        "https://challenges.cloudflare.com/turnstile/v0/siteverify",
        client::sequence().push(json!({ "success": false })).push(json!({
            "success": true,
            "action": "register",
            "hostname": "localhost",
        })),
    );
    let form = |token| {
        [
            ("name", "Turnstile Retry"),
            ("email", "retry@example.test"),
            ("password", "preview-only-password"),
            ("password_confirmation", "preview-only-password"),
            ("cf-turnstile-response", token),
        ]
    };
    let rejected = app
        .post("/register")
        .header("referer", "http://localhost/register")
        .header("x-inertia", "true")
        .form(form("expired-fixture-token"))
        .await;
    rejected
        .assert_redirect_to("http://localhost/register")
        .assert_session_has_input("name", "Turnstile Retry")
        .assert_session_has_input("email", "retry@example.test")
        .assert_session_missing_input("password")
        .assert_session_missing_input("password_confirmation")
        .assert_session_missing_input("cf-turnstile-response");
    assert!(User::first_where(User::email.eq("retry@example.test")).await?.is_none());

    let registration = app.get("/register").with_cookies_from(&rejected).await;
    let page = registration.assert_inertia();
    page.component("auth/register");
    assert_eq!(page.prop("previousName"), Some(&json!("Turnstile Retry")));
    assert_eq!(page.prop("previousEmail"), Some(&json!("retry@example.test")));
    assert_eq!(
        page.prop("errors.cf-turnstile-response"),
        Some(&json!(
            "Please complete the verification again, then create your account."
        )),
    );

    let accepted = app
        .post("/register")
        .with_cookies_from(&registration)
        .form(form("renewed-fixture-token"))
        .await;
    accepted.assert_redirect_to("/topics");

    app.get("/email/verify")
        .with_cookies_from(&accepted)
        .await
        .assert_inertia()
        .component("auth/verify-email");
    Ok(())
}

#[laravel::test]
async fn users_can_enable_and_confirm_two_factor_and_update_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let logged_in = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    logged_in.assert_redirect_to("/topics");

    app.get("/settings/security")
        .with_cookies_from(&logged_in)
        .await
        .assert_redirect_to("/user/confirm-password");

    let confirmed = app
        .post("/user/confirm-password")
        .with_cookies_from(&logged_in)
        .form([("password", "password")])
        .await;
    confirmed.assert_redirect();

    app.get("/settings/security")
        .with_cookies_from(&confirmed)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/security");

    app.post("/user/two-factor-authentication")
        .with_cookies_from(&confirmed)
        .await
        .assert_redirect();

    app.get("/user/two-factor-qr-code")
        .with_cookies_from(&confirmed)
        .await
        .assert_ok();

    app.get("/user/two-factor-secret-key")
        .with_cookies_from(&confirmed)
        .await
        .assert_ok();

    app.get("/user/two-factor-recovery-codes")
        .with_cookies_from(&confirmed)
        .await
        .assert_ok();

    app.put("/settings/password")
        .acting_as(&user)
        .form([
            ("current_password", "password"),
            ("password", "new-strong-password-123"),
            ("password_confirmation", "new-strong-password-123"),
        ])
        .await
        .assert_redirect();

    Ok(())
}
