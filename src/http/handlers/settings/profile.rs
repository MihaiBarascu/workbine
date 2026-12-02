use laravel::auth::{Auth, Authenticated, EmailVerification};
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::mail;
use laravel::model::update;
use laravel::prelude::*;

use crate::mail::AccountEmailChanged;
use crate::models::{SocialLink, User};
use crate::services::{content_moderation, image_uploads};
use crate::support::{field_error, rich_text, usernames};

const EMAIL_CHANGES_PER_HOUR: u32 = 3;

pub async fn edit(request: Request) -> Page {
    let status = request.session().ok().and_then(|s| s.get::<String>("status"));

    inertia::render(
        "settings/profile",
        props! {
            mustVerifyEmail => true,
            status => status,
        },
    )
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    verification: EmailVerification<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Redirect> {
    let payload: serde_json::Value = request.parse()?;
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() || name.chars().count() > 255 {
        return Err(field_error("name", "Please enter your name."));
    }

    let username_raw = payload.get("username").and_then(|v| v.as_str()).unwrap_or("");
    let username = usernames::normalize(username_raw);
    if !usernames::is_valid(&username) {
        return Err(field_error(
            "username",
            "Usernames must be 3–30 characters, start with a letter, and use only lowercase letters, numbers and hyphens.",
        ));
    }

    let email = payload
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    if email.is_empty() || !email.contains('@') || email.chars().count() > 255 {
        return Err(field_error("email", "Please enter a valid email address."));
    }

    let bio = payload
        .get("bio")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref b) = bio
        && b.chars().count() > 500
    {
        return Err(field_error("bio", "Bio must be at most 500 characters."));
    }

    let location = payload
        .get("location")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref l) = location
        && l.chars().count() > 100
    {
        return Err(field_error("location", "Location must be at most 100 characters."));
    }

    let website = payload
        .get("website")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref w) = website
        && (!rich_text::valid_link(w) || w.starts_with("mailto:"))
    {
        return Err(field_error("website", "Please enter a valid http:// or https:// URL."));
    }

    let public_email = payload
        .get("public_email")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref pe) = public_email
        && (!pe.contains('@') || pe.chars().count() > 255)
    {
        return Err(field_error(
            "public_email",
            "Please enter a valid public email address.",
        ));
    }

    let social_links: Option<Vec<SocialLink>> = match payload.get("social_links") {
        Some(serde_json::Value::Array(arr)) if !arr.is_empty() => {
            let mut list = Vec::new();
            for item in arr {
                let link: SocialLink = serde_json::from_value(item.clone())
                    .map_err(|_| field_error("social_links", "Invalid social link."))?;
                if !rich_text::valid_link(&link.url) || link.url.starts_with("mailto:") {
                    return Err(field_error(
                        "social_links",
                        "Social links must use http:// or https:// URLs.",
                    ));
                }
                list.push(link);
            }
            Some(list)
        }
        _ => None,
    };

    let email_changed = email != user.email;
    if email_changed {
        let current_pw = payload.get("current_password").and_then(|v| v.as_str()).unwrap_or("");
        if current_pw.is_empty() || !hash::check(&Password::from(current_pw.to_string()), &user.password).await {
            return Err(field_error(
                "current_password",
                "The provided password does not match your current password.",
            ));
        }

        if User::query()
            .filter(User::email.eq(&email) & User::id.ne(user.id))
            .exists()
            .await?
        {
            return Err(field_error("email", "The email has already been taken."));
        }

        throttle_email_changes(user.id, &email).await?;
    }

    if User::query()
        .filter(User::username.eq(&username) & User::id.ne(user.id))
        .exists()
        .await?
    {
        return Err(field_error("username", "This username is already taken."));
    }

    let links_text = social_links
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|l| format!("{} {}", l.platform, l.url))
        .collect::<Vec<_>>()
        .join("\n");

    content_moderation::check_text(
        Some(&user),
        &[
            ("name", &name),
            ("username", &username),
            ("bio", bio.as_deref().unwrap_or("")),
            ("location", location.as_deref().unwrap_or("")),
            ("website", website.as_deref().unwrap_or("")),
            ("public_email", public_email.as_deref().unwrap_or("")),
            ("social_links", &links_text),
        ],
        "profile",
        "name",
        None,
    )
    .await?;

    let prev_email = user.email.clone();
    let prev_verified = user.email_verified_at.is_some();
    let new_verified_at = if email_changed { None } else { user.email_verified_at };

    update!(user {
        name: name,
        username: Some(username),
        email: email.clone(),
        bio: bio,
        location: location,
        website: website,
        public_email: public_email,
        social_links: social_links.map(laravel::db::Json),
        email_verified_at: new_verified_at,
    })
    .await?;

    if email_changed {
        verification.send_link(&user).await?;
        if prev_verified {
            let _ = mail::to(&prev_email)
                .send(AccountEmailChanged {
                    user_name: user.name.clone(),
                    old_email: prev_email,
                    new_email: email,
                })
                .await;
        }
        session.flash("status", "verification-link-sent");
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Profile updated." }),
    )?;

    Ok(Redirect::to("/settings/profile"))
}

pub async fn destroy(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Redirect> {
    let payload: serde_json::Value = request.parse()?;
    let password = payload.get("password").and_then(|v| v.as_str()).unwrap_or("");
    if password.is_empty() || !hash::check(&Password::from(password.to_string()), &user.password).await {
        return Err(field_error("password", "The provided password is incorrect."));
    }

    let images = image_uploads::delete_account_images(user.id).await?;
    auth.logout().await?;
    user.delete().await?;
    for img in images {
        image_uploads::discard(Some(img)).await;
    }

    Ok(Redirect::to("/"))
}

async fn throttle_email_changes(user_id: i64, email: &str) -> laravel::Result<()> {
    let digest = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(email.to_lowercase().as_bytes()));
    let keys = [format!("email-changes:{user_id}"), format!("email-changes:to:{digest}")];
    for key in &keys {
        let hits: u32 = laravel::cache::get(key).await.ok().flatten().unwrap_or(0);
        if hits >= EMAIL_CHANGES_PER_HOUR {
            return Err(field_error(
                "email",
                "Too many email changes. Please try again in 60 minutes.",
            ));
        }
    }
    for key in &keys {
        let hits: u32 = laravel::cache::get(key).await.ok().flatten().unwrap_or(0);
        let _ = laravel::cache::put(key, hits + 1, 1.hours()).await;
    }
    Ok(())
}
