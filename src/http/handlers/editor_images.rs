use laravel::auth::Authenticated;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::storage;

use crate::models::User;
use crate::services::image_uploads;

#[laravel::input]
#[validate(authenticated)]
pub struct EditorImageInput {
    #[validate(required, image, max_kilobytes(5120))]
    pub image: UploadedFile,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<EditorImageInput>,
) -> laravel::Result<Response> {
    let bytes = form.image.bytes().await?;
    let image = image_uploads::store(&user, &bytes, "image", true).await?;
    let url = storage::disk(&image.disk)?.url(&image.path).await?;

    let body = serde_json::json!({
        "id": image.id,
        "url": url,
        "width": image.width,
        "height": image.height,
    });

    Ok(Response::new(Json(body)).with_status(201))
}
