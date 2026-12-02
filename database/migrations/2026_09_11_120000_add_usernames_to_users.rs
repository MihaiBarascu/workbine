use std::collections::HashSet;

use laravel::db::{self, AnyTransaction};
use regex::Regex;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("username").length(30).nullable().unique();
        })
        .await?;

    let rows = db::query!("SELECT id, name FROM users ORDER BY id")
        .select()
        .await?;

    if rows.is_empty() {
        return Ok(());
    }

    let valid_re = Regex::new(r"^[a-z][a-z0-9-]{2,29}$").expect("valid username regex");
    let mut used = HashSet::<String>::new();

    for row in rows {
        let id: i64 = row.try_get("id")?;
        let name: String = row.try_get("name")?;
        let username = next_username(&name, &valid_re, &mut used);
        db::query!("UPDATE users SET username = {username} WHERE id = {id}")
            .update()
            .await?;
    }

    Ok(())
}

fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in input.chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

fn next_username(display_name: &str, valid_re: &Regex, used: &mut HashSet<String>) -> String {
    let reserved = [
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

    let slug: String = if display_name.contains('@') {
        String::new()
    } else {
        slugify(display_name).chars().take(30).collect()
    };

    let base = if valid_re.is_match(&slug) && !reserved.contains(&slug.as_str()) {
        slug
    } else {
        "member".to_string()
    };

    for n in 1usize.. {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let max_base = 30usize.saturating_sub(suffix.len());
        let trimmed: String = base.chars().take(max_base).collect();
        let candidate = format!("{}{suffix}", trimmed.trim_end_matches('-'));
        if !used.contains(&candidate) {
            used.insert(candidate.clone());
            return candidate;
        }
    }

    unreachable!()
}
