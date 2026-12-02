use laravel::auth::Auth;
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct LoginRequest {
    #[transform(lowercase)]
    #[validate(required, email)]
    pub email: String,
    #[validate(required)]
    pub password: Password,
    pub remember: Option<bool>,
}

#[laravel::auth::page(login)]
pub async fn create(request: Request) -> Page {
    let status = request.session().ok().and_then(|s| s.get::<String>("status"));

    inertia::render(
        "auth/login",
        props! {
            canResetPassword => true,
            canRegister => true,
            status => status,
        },
    )
}

pub async fn store(auth: Auth<User>, session: Session, Valid(form): Valid<LoginRequest>) -> laravel::Result<Redirect> {
    let user = User::first_where(User::email.eq(&form.email)).await?;
    let valid = match user {
        Some(ref u) => hash::check(&form.password, &u.password).await,
        None => false,
    };

    if !valid {
        return Err(crate::support::field_error(
            "email",
            "These credentials do not match our records.",
        ));
    }

    let remember = form.remember.unwrap_or(false);
    let user = user.expect("checked valid");
    if user.has_two_factor_enabled() {
        session.put("login.id", user.id);
        session.put("login.remember", remember);
        return Ok(Redirect::to("/two-factor-challenge"));
    }

    auth.login(&user).remember(remember).await?;
    Ok(Redirect::to("/topics"))
}

pub async fn destroy(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    Ok(Redirect::to("/"))
}
