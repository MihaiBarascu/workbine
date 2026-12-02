use laravel::http::{Next, middleware};
use laravel::prelude::*;

#[middleware]
pub async fn add_security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;

    if !response.headers().contains_key("referrer-policy") {
        response
            .headers_mut()
            .insert("referrer-policy", "strict-origin-when-cross-origin".parse().unwrap());
    }

    if !laravel::config().app.debug {
        let is_html = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.starts_with("text/html"));

        if is_html && !response.headers().contains_key("content-security-policy") {
            let csp = [
                "default-src 'self'",
                "script-src 'self' 'unsafe-inline' https://challenges.cloudflare.com",
                "style-src 'self' 'unsafe-inline'",
                "img-src 'self' data: blob: https://*.googleusercontent.com https:",
                "font-src 'self'",
                "connect-src 'self'",
                "frame-src https://challenges.cloudflare.com",
                "frame-ancestors 'self'",
                "base-uri 'self'",
                "form-action 'self'",
                "object-src 'none'",
            ]
            .join("; ");
            if let Ok(val) = csp.parse() {
                response.headers_mut().insert("content-security-policy", val);
            }
        }
    }

    response
}
