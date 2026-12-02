use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Experience, Method, User};

#[model]
pub struct CommunityNotification {
    pub id: i64,
    pub user_id: i64,
    pub actor_id: i64,
    pub method_id: i64,
    pub experience_id: Option<i64>,
    pub read_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "actor_id")]
    pub actor: BelongsTo<User>,
    #[belongs_to]
    pub method: BelongsTo<Method>,
    #[belongs_to]
    pub experience: BelongsTo<Option<Experience>>,
}
