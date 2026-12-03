use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::http::middleware::{HandleInertiaRequests, add_release_revision, add_security_headers};
use crate::models::User;
use crate::routes;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_errors(|errors, _| {
            errors.dont_flash(["cf-turnstile-response"]);
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes);
        })
        .with_middleware(|middleware, config| {
            let mut trusted_hosts = vec![
                "127.0.0.1".to_owned(),
                "localhost".to_owned(),
                "workbine.com".to_owned(),
                "*.workbine.com".to_owned(),
            ];
            if let Ok(parsed) = url::Url::parse(&config.app.url)
                && let Some(host) = parsed.host_str()
            {
                let host = host.to_ascii_lowercase();
                if !trusted_hosts.contains(&host) {
                    trusted_hosts.push(host.clone());
                }
                if host.parse::<std::net::IpAddr>().is_err() {
                    let wildcard = format!("*.{host}");
                    if !trusted_hosts.contains(&wildcard) {
                        trusted_hosts.push(wildcard);
                    }
                }
            }

            middleware
                .trust_hosts(trusted_hosts)
                .trust_proxies(["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "127.0.0.1"])
                .append(add_release_revision)
                .append(add_security_headers)
                .web(|web| {
                    web.append(inertia::middleware(HandleInertiaRequests));
                });
        })
}

pub fn create() -> Application {
    configure().create()
}
