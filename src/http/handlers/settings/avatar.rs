use laravel::auth::Authenticated;
use laravel::http::UploadedFile;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::{MediaImage, User};
use crate::services::image_uploads;

#[laravel::input]
#[validate(authenticated)]
pub struct AvatarUploadInput {
    #[validate(required, image, max_kilobytes(5120))]
    pub avatar: UploadedFile,
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<AvatarUploadInput>,
) -> laravel::Result<Redirect> {
    let bytes = form.avatar.bytes().await?;
    let image = image_uploads::store(&user, &bytes, "avatar", false).await?;

    let prev = match user.avatar_image_id {
        Some(id) => MediaImage::find(id).await?,
        None => None,
    };

    if let Err(err) = update!(user {
        avatar_image_id: Some(image.id)
    })
    .await
    {
        image_uploads::discard(Some(image)).await;
        return Err(err);
    }

    if let Some(mut p) = prev {
        let _ = update!(p { pending_deletion: true }).await;
        image_uploads::discard(Some(p)).await;
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Profile photo updated." }),
    )?;

    Ok(Redirect::to("/settings/profile"))
}

pub async fn destroy(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    let prev = match user.avatar_image_id {
        Some(id) => MediaImage::find(id).await?,
        None => None,
    };

    update!(user {
        avatar_image_id: None::<i64>
    })
    .await?;

    if let Some(mut p) = prev {
        let _ = update!(p { pending_deletion: true }).await;
        image_uploads::discard(Some(p)).await;
    }

    inertia::flash(
        "toast",
        serde_json::json!({ "type": "success", "message": "Profile photo removed." }),
    )?;

    Ok(Redirect::to("/settings/profile"))
}
