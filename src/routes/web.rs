use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::inertia::{self, props};
use laravel::prelude::*;

use crate::http::handlers::{
    auth, community_notifications, content_reports, editor_images, experiences, members, methods, moderation,
    saved_topics, settings, sitemap, topic_likes, topics,
};
use crate::http::middleware::throttle_uploads;

pub fn routes(route: &mut Router) {
    // Health check (runs global middleware so revision & security headers apply)
    route.get("/up", async || {
        (
            [("content-type", "text/html; charset=utf-8")],
            "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Application up</title></head><body></body></html>",
        )
    });

    // Public pages & SEO
    route.get("/sitemap.xml", sitemap::index);
    route.get("/community/guide", async || {
        inertia::render("community/guide", props! {})
    });
    route.get("/community/reputation", async || {
        inertia::render("community/reputation", props! {})
    });
    route.get("/privacy", async || inertia::render("legal/privacy", props! {}));
    route.get("/terms", async || inertia::render("legal/terms", props! {}));

    route.get("/", topics::index);
    route.get("/topics", topics::index);

    // 301 legacy redirects
    route.get("/goals", async || Redirect::to("/topics").permanent());
    route.get("/goals/create", async || Redirect::to("/topics/create").permanent());

    // Member profiles (numeric legacy redirect vs username)
    route.get("/members/{member}", members::dispatch);

    route.get("/.well-known/passkey-endpoints", auth::passkeys::well_known);

    // Guest-only auth routes
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::authenticated_session::create);
        route
            .post("/login", auth::authenticated_session::store)
            .middleware(Throttle::per_minute(5));

        route.get("/register", auth::registered_user::create);
        route
            .post("/register", auth::registered_user::store)
            .middleware(Throttle::per_minute(10));

        route.get("/forgot-password", auth::password_reset::create);
        route
            .post("/forgot-password", auth::password_reset::store)
            .middleware(Throttle::per_minute(10));
        route.get("/reset-password/{token}", auth::password_reset::edit);
        route.post("/reset-password", auth::password_reset::update);

        route.get("/two-factor-challenge", auth::two_factor::challenge_create);
        route
            .post("/two-factor-challenge", auth::two_factor::challenge_store)
            .middleware(Throttle::per_minute(5));

        route.get("/auth/google", auth::google::redirect);
        route.get("/auth/google/callback", auth::google::callback);

        route.get("/passkeys/login/options", auth::passkeys::auth_options);
        route
            .post("/passkeys/login", auth::passkeys::auth_store)
            .middleware(Throttle::per_minute(10));
    });

    // Authenticated routes (unverified allowed)
    route.middleware(Authenticate).group(|route| {
        route.post("/logout", auth::authenticated_session::destroy);

        route.get("/email/verify", auth::email_verification::notice);
        route.get("/email/verify/{id}/{hash}", auth::email_verification::verify);
        route
            .post("/email/verification-notification", auth::email_verification::send)
            .middleware(Throttle::per_minute(6));

        route.get("/user/confirm-password", auth::confirm_password::show);
        route.post("/user/confirm-password", auth::confirm_password::store);

        route.post("/user/two-factor-authentication", auth::two_factor::enable);
        route.delete("/user/two-factor-authentication", auth::two_factor::disable);
        route.post("/user/confirmed-two-factor-authentication", auth::two_factor::confirm);
        route.get("/user/two-factor-qr-code", auth::two_factor::qr_code);
        route.get("/user/two-factor-secret-key", auth::two_factor::secret_key);
        route.get("/user/two-factor-recovery-codes", auth::two_factor::recovery_codes);
        route.post(
            "/user/two-factor-recovery-codes",
            auth::two_factor::regenerate_recovery_codes,
        );

        route.get("/user/passkeys/options", auth::passkeys::register_options);
        route.post("/user/passkeys", auth::passkeys::register_store);
        route.delete("/passkeys/{id}", auth::passkeys::register_destroy);
        route.post("/passkeys/confirm/options", auth::passkeys::confirm_options);
        route.post("/passkeys/confirm", auth::passkeys::confirm_store);

        // Notifications
        route.get("/notifications", community_notifications::index);
        route
            .post("/notifications/read", community_notifications::read_all)
            .middleware(Throttle::per_minute(60));
        route
            .post("/notifications/{id}/open", community_notifications::open)
            .middleware(Throttle::per_minute(60));

        // Content reports
        route.get("/reports/{type}/{id}/create", content_reports::create);
        route
            .post("/reports/{type}/{id}", content_reports::store)
            .middleware(Throttle::per_minute(5));

        // Settings
        route.get("/settings", async || Redirect::to("/settings/profile"));
        route.get("/settings/profile", settings::profile::edit);
        route
            .patch("/settings/profile", settings::profile::update)
            .middleware(Throttle::per_minute(20));
        route.delete("/settings/profile", settings::profile::destroy);
        route
            .post("/settings/profile/avatar", settings::avatar::store)
            .middleware((Throttle::per_minute(20), throttle_uploads));
        route
            .delete("/settings/profile/avatar", settings::avatar::destroy)
            .middleware(Throttle::per_minute(20));

        route.get("/settings/security", settings::security::edit);
        route
            .put("/settings/password", settings::security::update)
            .middleware(Throttle::per_minute(6));
        route.get("/settings/appearance", settings::security::appearance);
    });

    // Authenticated + verified routes
    route.middleware((Authenticate, RequireVerifiedEmail)).group(|route| {
        route.get("/dashboard", async || Redirect::to("/topics"));

        route
            .post("/editor/images", editor_images::store)
            .middleware((Throttle::per_minute(20), throttle_uploads));

        route.get("/topics/create", topics::create);
        route
            .post("/topics", topics::store)
            .middleware(Throttle::per_minute(20));
        route.get("/topics/{topic}/edit", topics::edit);
        route
            .patch("/topics/{topic}", topics::update)
            .middleware(Throttle::per_minute(20));

        route.get("/topics/{topic}/methods/create", methods::create);
        route
            .post("/topics/{topic}/methods", methods::store)
            .middleware(Throttle::per_minute(20));
        route.get("/topics/{topic}/methods/{method}/edit", methods::edit);
        route
            .patch("/topics/{topic}/methods/{method}", methods::update)
            .middleware(Throttle::per_minute(20));
        route
            .post("/topics/{topic}/methods/{method}/updates", methods::add_update)
            .middleware(Throttle::per_minute(20));

        route.get(
            "/topics/{topic}/methods/{method}/experiences/create",
            experiences::create,
        );
        route
            .put("/topics/{topic}/methods/{method}/experience", experiences::store)
            .middleware((Throttle::per_minute(20), throttle_uploads));
        route
            .delete("/topics/{topic}/methods/{method}/experience", experiences::destroy)
            .middleware(Throttle::per_minute(20));

        route.get("/saved", saved_topics::index);
        route.get("/topics/{topic}/save", saved_topics::create);
        route
            .put("/topics/{topic}/saved", saved_topics::store)
            .middleware(Throttle::per_minute(60));
        route
            .delete("/topics/{topic}/saved", saved_topics::destroy)
            .middleware(Throttle::per_minute(60));

        route.get("/topics/{topic}/like", topic_likes::create);
        route
            .put("/topics/{topic}/like", topic_likes::store)
            .middleware(Throttle::per_minute(60));
        route
            .delete("/topics/{topic}/like", topic_likes::destroy)
            .middleware(Throttle::per_minute(60));

        // Moderation
        route.get("/moderation", moderation::index);
        route
            .post("/moderation/members/{id}/restore", moderation::restore_publishing)
            .middleware(Throttle::per_minute(30));
        route.get("/moderation/review/{id}/image", moderation::image);
        route.get("/moderation/{kind}/{id}", moderation::show);
        route
            .post("/moderation/{kind}/{id}", moderation::decide)
            .middleware(Throttle::per_minute(30));
    });

    // Public topic & method detail routes (after /topics/create so static segment wins)
    route.get("/topics/{topic}/methods/{method}", methods::show);
    route.get("/topics/{topic}/method-updates/{update}", methods::redirect_update);
    route.get("/topics/{topic}/methods/{method}/experiences", experiences::index);
    route.get("/topics/{topic}", topics::show);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
