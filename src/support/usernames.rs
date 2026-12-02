use rand::Rng;
use regex::Regex;

use crate::models::User;
use crate::support::topic_discovery::slugify;

const RESERVED: &[&str] = &[
    "account",
    "accounts",
    "admin",
    "administrator",
    "api",
    "auth",
    "contact",
    "help",
    "login",
    "logout",
    "members",
    "moderator",
    "official",
    "register",
    "root",
    "security",
    "settings",
    "staff",
    "support",
    "system",
    "workbine",
    "www",
];

pub fn normalize(username: &str) -> String {
    username.trim().to_lowercase()
}

pub fn is_valid(username: &str) -> bool {
    let re = Regex::new(r"^[a-z][a-z0-9-]{2,29}$").expect("valid username regex");
    re.is_match(username) && !RESERVED.contains(&username)
}

pub fn base(display_name: &str) -> String {
    let slug: String = if display_name.contains('@') {
        String::new()
    } else {
        slugify(display_name).chars().take(30).collect()
    };

    if is_valid(&slug) { slug } else { "member".to_string() }
}

pub async fn generate(display_name: &str) -> laravel::Result<String> {
    let prefix: String = base(display_name)
        .chars()
        .take(21)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string();

    loop {
        let suffix: String = rand::thread_rng()
            .sample_iter(&rand::distributions::Alphanumeric)
            .take(8)
            .map(|c| (c as char).to_ascii_lowercase())
            .collect();
        let candidate = format!("{prefix}-{suffix}");
        let exists = User::query().filter(User::username.eq(&candidate)).exists().await?;
        if !exists {
            return Ok(candidate);
        }
    }
}
