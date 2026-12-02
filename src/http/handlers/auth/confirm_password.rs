use laravel::auth::Authenticated;
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmPasswordInput {
    #[validate(required)]
    pub password: Password,
}

pub async fn show() -> Page {
    inertia::render("auth/confirm-password", props! {})
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    Valid(form): Valid<ConfirmPasswordInput>,
) -> laravel::Result<Redirect> {
    if !hash::check(&form.password, &user.password).await {
        return Err(crate::support::field_error(
            "password",
            "The provided password is incorrect.",
        ));
    }

    let now_ts = laravel::now().timestamp().as_second();
    session.put("auth.password_confirmed_at", now_ts);

    Ok(Redirect::to("/topics"))
}
