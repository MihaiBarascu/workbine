use laravel::config::filesystems::{Filesystems, S3Disk};
use laravel::config::{self, Env};

#[config::section]
fn filesystems(env: &Env) -> Filesystems {
    let mut filesystems = Filesystems::from_env(env);

    if let Some(bucket) = env.get::<String>("R2_BUCKET").filter(|s| !s.is_empty()) {
        let mut r2 = S3Disk::new(bucket, "auto").path_style();

        if let Some(endpoint) = env.get::<String>("R2_ENDPOINT").filter(|s| !s.is_empty()) {
            r2 = r2.endpoint(endpoint);
        }

        if let (Some(access_key), Some(secret_key)) = (
            env.get::<String>("R2_ACCESS_KEY_ID").filter(|s| !s.is_empty()),
            env.get::<String>("R2_SECRET_ACCESS_KEY").filter(|s| !s.is_empty()),
        ) {
            r2 = r2.credentials(access_key, secret_key);
        }

        r2.public_url = env.get::<String>("R2_PUBLIC_URL").filter(|s| !s.is_empty());
        filesystems.add_disk("r2", r2);
    }

    filesystems
}
