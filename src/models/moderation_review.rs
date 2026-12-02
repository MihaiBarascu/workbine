use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::User;

#[model]
pub struct ModerationReview {
    pub id: i64,
    pub user_id: i64,
    #[serde(skip)]
    pub fingerprint: String,
    pub context: String,
    #[serde(skip)]
    pub payload: Option<Encrypted<Value>>,
    pub categories: Value,
    #[default]
    pub status: String,
    #[serde(skip)]
    pub review_note: Option<Encrypted<String>>,
    pub reviewed_at: Option<Timestamp>,
    pub reviewed_by: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
