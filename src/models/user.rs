use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken};
use laravel::db;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Experience, MediaImage, Method, Passkey, Topic};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
pub struct SocialLink {
    pub platform: String,
    pub url: String,
}

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub username: Option<String>,
    pub email: String,
    pub bio: Option<String>,
    pub location: Option<String>,
    pub website: Option<String>,
    pub public_email: Option<String>,
    pub social_links: Option<laravel::db::Json<Vec<SocialLink>>>,
    pub google_id: Option<String>,
    pub avatar: Option<String>,
    pub avatar_image_id: Option<i64>,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub publishing_suspended_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub two_factor_secret: Option<String>,
    #[serde(skip)]
    pub two_factor_recovery_codes: Option<String>,
    pub two_factor_confirmed_at: Option<Timestamp>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "avatar_image_id")]
    #[serde(skip)]
    pub avatar_image: BelongsTo<Option<MediaImage>>,
    #[has_many]
    pub topics: HasMany<Topic>,
    #[has_many]
    pub methods: HasMany<Method>,
    #[has_many]
    pub experiences: HasMany<Experience>,
    #[has_many]
    pub passkeys: HasMany<Passkey>,
}

impl User {
    pub fn has_two_factor_enabled(&self) -> bool {
        self.two_factor_secret.is_some() && self.two_factor_confirmed_at.is_some()
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        let username: String = fake.unique().slug().chars().take(30).collect();
        create!(User {
            name: fake.name(),
            username: Some(username),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }

    pub fn suspended(self) -> Self {
        self.state(|user, _| user.publishing_suspended_at(Some(laravel::now())))
    }
}
