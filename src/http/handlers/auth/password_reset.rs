use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPasswordInput {
    #[transform(lowercase)]
    #[validate(required, email)]
    pub email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPasswordInput {
    #[validate(required)]
    pub token: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    pub email: String,
    #[validate(required, password, confirmed)]
    pub password: Password,
}

#[laravel::query]
pub struct ResetPasswordQuery {
    pub email: Option<String>,
}

pub async fn create(request: Request) -> Page {
    let status = request.session().ok().and_then(|s| s.get::<String>("status"));

    inertia::render("auth/forgot-password", props! { status => status })
}

pub async fn store(passwords: Passwords<User>, Valid(form): Valid<ForgotPasswordInput>) -> laravel::Result<Redirect> {
    passwords.send_reset_link(&form.email).await?;

    Ok(Redirect::back().with("status", "A reset link will be sent if the account exists."))
}

#[laravel::auth::page(reset_password)]
pub async fn edit(Params(token): Params<String>, Query(query): Query<ResetPasswordQuery>) -> Page {
    inertia::render(
        "auth/reset-password",
        props! {
            email => query.email.unwrap_or_default(),
            token => token,
            passwordRules => "min:8",
        },
    )
}

pub async fn update(passwords: Passwords<User>, Valid(form): Valid<ResetPasswordInput>) -> laravel::Result<Redirect> {
    passwords.reset(&form.email, &form.token, &form.password).await?;

    Ok(Redirect::to("/login").with("status", "Your password has been reset."))
}
