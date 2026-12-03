use crate::models::User;
use crate::services::turnstile;
use crate::support::{field_error, usernames};
use laravel::auth::{Auth, EmailVerification};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;

#[laravel::input]
#[validate(anyone)]
pub struct RegisterForm {
    pub name: String,
    pub email: String,
    pub password: String,
    pub password_confirmation: Option<String>,
    #[serde(rename = "cf-turnstile-response")]
    pub cf_turnstile_response: Option<String>,
}

pub async fn create(request: Request) -> Page {
    inertia::render(
        "auth/register",
        props! {
            passwordRules => "min:8",
            turnstileSiteKey => turnstile::site_key(),
            previousName => request.old::<String>("name").unwrap_or_default(),
            previousEmail => request.old::<String>("email").unwrap_or_default(),
        },
    )
}

pub async fn store(
    auth: Auth<User>,
    verification: EmailVerification<User>,
    request: Request,
) -> laravel::Result<Redirect> {
    let form: RegisterForm = request.parse()?;
    let name = form.name.trim().to_string();
    let email = form.email.trim().to_lowercase();

    if name.is_empty() || name.chars().count() > 255 {
        return Err(field_error("name", "Please enter your name."));
    }
    if email.is_empty() || !email.contains('@') || email.chars().count() > 255 {
        return Err(field_error("email", "Please enter a valid email address."));
    }
    if form.password.len() < 8 {
        return Err(field_error("password", "Password must be at least 8 characters."));
    }
    if form.password_confirmation.as_deref() != Some(form.password.as_str()) {
        return Err(field_error(
            "password_confirmation",
            "The password confirmation does not match.",
        ));
    }

    if turnstile::enabled() {
        let token = form.cf_turnstile_response.as_deref().unwrap_or("");
        if token.trim().is_empty() {
            return Err(field_error(
                "cf-turnstile-response",
                "Please complete the verification, then create your account.",
            ));
        }
        if let Err((field, msg)) = turnstile::validate(token).await {
            return Err(field_error(field, msg));
        }
    }

    if User::query().filter(User::email.eq(&email)).exists().await? {
        return Err(field_error("email", "The email has already been taken."));
    }

    let username = usernames::generate(&name).await?;
    let password = Password::from(form.password);

    let user = create!(User {
        name,
        username: Some(username),
        email,
        password: &password,
    })
    .await?;

    auth.login(&user).await?;
    verification.send_link(&user).await?;

    Ok(Redirect::to("/topics"))
}
