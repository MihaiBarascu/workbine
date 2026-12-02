use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::hash::Password;
use laravel::model::{create, update};
use laravel::prelude::*;
use rand::Rng;

use crate::models::User;
use crate::support::usernames;

pub async fn redirect() -> laravel::Result<Redirect> {
    social::provider(Provider::GOOGLE)
        .with([("prompt", "select_account")])
        .redirect()
}

pub async fn callback(auth: Auth<User>, request: Request) -> laravel::Result<Redirect> {
    let profile = match social::user(Provider::GOOGLE).await {
        Ok(profile) => profile,
        Err(social::Error::Denied) => return Ok(Redirect::to("/login")),
        Err(error) => return Err(error.into()),
    };

    if profile.id.trim().is_empty() {
        laravel::abort!(403, "Google did not provide a valid account identifier.");
    }

    let Some(email) = profile.verified_email() else {
        laravel::abort!(403, "Google did not provide a verified email address.");
    };

    let mut user = User::first_where(User::google_id.eq(&profile.id)).await?;

    if user.is_none()
        && let Some(existing) = User::first_where(User::email.eq(email)).await?
    {
        if existing.google_id.as_deref().is_some_and(|gid| gid != profile.id) {
            laravel::abort!(409, "This email address is already linked to another Google account.");
        }

        if existing.email_verified_at.is_none() {
            return Ok(Redirect::to("/login").with_errors(
                laravel::validation::InvalidInput::new().with(
                    "google",
                    "This email already has a Workbine account that was never confirmed. Reset its password with “Forgot your password?”: that confirms the email, and Continue with Google works after that.",
                ),
            ));
        }

        user = Some(existing);
    }

    let user = if let Some(mut existing) = user {
        let verified_at = existing.email_verified_at.or_else(|| {
            existing
                .email
                .eq_ignore_ascii_case(email)
                .then(|| laravel::now().timestamp())
        });
        update!(existing {
            google_id: Some(profile.id.clone()),
            avatar: profile.avatar.clone(),
            email_verified_at: verified_at,
        })
        .await?;
        existing
    } else {
        let name = profile
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Member")
            .to_string();
        let username = usernames::generate(&name).await?;
        let random_pw: String = (0..64)
            .map(|_| {
                let idx = rand::thread_rng().gen_range(0..62);
                b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"[idx] as char
            })
            .collect();
        let password = Password::from(random_pw);

        create!(User {
            name,
            username: Some(username),
            email: email.to_string(),
            google_id: Some(profile.id),
            avatar: profile.avatar,
            password: &password,
            email_verified_at: Some(laravel::now()),
        })
        .await?
    };

    if user.has_two_factor_enabled() {
        let session = request.session()?;
        session.put("login.id", user.id);
        session.put("login.remember", true);
        return Ok(Redirect::to("/two-factor-challenge"));
    }

    auth.login(&user).remember(true).await?;
    Ok(Redirect::to("/"))
}
