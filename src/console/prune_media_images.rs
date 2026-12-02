use laravel::console::{Console, command};

use crate::services::image_uploads;

#[command("media:prune")]
pub async fn prune_media_images(console: &mut Console) -> laravel::Result<()> {
    let (deleted, failed) = image_uploads::prune().await?;
    console.info(format!(
        "Pruned unreferenced media images: deleted={deleted}, failed={failed}"
    ));
    Ok(())
}
