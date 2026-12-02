use laravel::auth::{Authenticated, EmailVerification, InvalidVerificationLink};
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::url::InvalidSignature;

use crate::models::User;

#[laravel::auth::page(verification_notice)]
pub async fn notice(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    if user.email_verified_at.is_some() {
        return Ok(Redirect::to("/topics").into_response());
    }

    let status = request.session().ok().and_then(|s| s.get::<String>("status"));

    Ok(inertia::render("auth/verify-email", props! { status => status }).into_response())
}

#[laravel::auth::page(verify_email)]
pub async fn verify(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if let Err(error) = verification.verify().await {
        if error.is::<InvalidSignature>() || error.is::<InvalidVerificationLink>() {
            return Ok(Redirect::to("/email/verify").with(
                "status",
                "That verification link has expired or is invalid. Please request a new one.",
            ));
        }
        return Err(error);
    }

    Ok(Redirect::to("/topics").with("status", "Your email is verified."))
}

pub async fn send(
    Authenticated(user): Authenticated<User>,
    verification: EmailVerification<User>,
) -> laravel::Result<Redirect> {
    if user.email_verified_at.is_some() {
        return Ok(Redirect::to("/topics"));
    }

    verification.send_link(&user).await?;

    Ok(Redirect::back().with("status", "verification-link-sent"))
}
