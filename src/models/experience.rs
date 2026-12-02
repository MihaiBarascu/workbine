use laravel::auth::policy;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, civil::Date};
use serde_json::Value;

use crate::models::{MediaImage, Method, User};

#[model]
pub struct Experience {
    pub id: i64,
    pub method_id: i64,
    pub user_id: i64,
    pub outcome: String,
    pub body: String,
    pub body_document: Option<Value>,
    pub evidence_url: Option<String>,
    pub evidence_image_id: Option<i64>,
    pub tried_on: Option<Date>,
    pub hidden_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub method: BelongsTo<Method>,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many(foreign_key = "gallery_experience_id")]
    pub photos: HasMany<MediaImage>,
}

pub struct ExperiencePolicy;

#[policy]
impl ExperiencePolicy {
    pub fn update(user: &User, experience: &Experience) -> bool {
        user.id == experience.user_id
    }

    pub fn delete(user: &User, experience: &Experience) -> bool {
        user.id == experience.user_id
    }
}

#[factory(Experience)]
pub struct ExperienceFactory;

impl ExperienceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Experience> {
        create!(Experience {
            method: Method::factory(),
            user: User::factory(),
            outcome: "worked".to_string(),
            body: fake.paragraph(),
        })
    }
}
