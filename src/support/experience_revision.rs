use sha2::{Digest, Sha256};

use crate::models::Experience;
use crate::support::field_error;
use crate::support::photos::{self, GalleryTarget};

pub async fn token(experience: Option<&Experience>) -> laravel::Result<String> {
    let Some(exp) = experience else {
        return Ok("new".to_string());
    };

    let gallery = photos::fingerprint(GalleryTarget::Experience(exp.id)).await?;
    let payload = serde_json::json!({
        "id": exp.id,
        "method_id": exp.method_id,
        "user_id": exp.user_id,
        "outcome": exp.outcome,
        "body": exp.body,
        "body_document": exp.body_document,
        "evidence_url": exp.evidence_url,
        "photos": gallery,
        "tried_on": exp.tried_on.map(|d| d.to_string()),
        "updated_at": exp.updated_at.as_second(),
    });
    let json = serde_json::to_vec(&payload).map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(hex::encode(Sha256::digest(json)))
}

pub async fn assert_matches(experience: Option<&Experience>, revision: &str) -> laravel::Result<()> {
    let expected = token(experience).await?;
    if !constant_time_eq(expected.as_bytes(), revision.as_bytes()) {
        return Err(field_error(
            "experience_revision",
            "Your response changed or was removed while you were editing. Copy your draft and reload the latest response before trying again.",
        ));
    }
    Ok(())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b.iter()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
