use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Topic, User};

#[model]
pub struct SavedTopic {
    pub id: i64,
    pub user_id: i64,
    pub topic_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub topic: BelongsTo<Topic>,
}
