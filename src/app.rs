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
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes);
        })
        .with_middleware(|middleware, _| {
            middleware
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
