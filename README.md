# Workbine

Workbine is a community product for practical knowledge. People publish a topic, the methods that worked for them, their experiences with other people's methods, and the evidence behind the results.

`Topic -> Methods -> Experiences -> Evidence`

Live at [workbine.com](https://workbine.com).

| Topic with shared methods                                                   | Method page                                                        |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| ![Topic page listing the methods people shared](docs/screenshots/topic.png) | ![Method page with the full approach](docs/screenshots/method.png) |

## Stack

- **Frontend:** React 19, Inertia 3, TypeScript, Tailwind CSS and shadcn/ui components, with Inertia server-side rendering on Node.
- **Backend:** Rust, using [`laravel-rust`](https://crates.io/crates/laravel-rust) 0.1 (Tokio + Axum) with Laravel-style routing, migrations, queues and console commands.
- **Data and services:** PostgreSQL in production, SQLite for local development and tests; Resend for transactional e-mail; Cloudflare R2 (S3-compatible) for uploaded images.
- **Deployment:** one Docker image per commit, built by GitHub Actions and deployed with Dokploy, staging first and production after approval. The image runs the web server, the queue worker and the SSR server under Supervisor. See [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md).

The application is a single monolith on purpose, to keep product iteration fast.

## From PHP to Rust

Workbine was first built on Laravel 13 (PHP) with the same React/Inertia frontend. On 2026-12-02 the backend was migrated to `laravel-rust` in [#80](https://github.com/MihaiBarascu/workbine/pull/80): the 23 database migrations, models and policies, authentication (registration, e-mail verification, password reset, TOTP two-factor, passkeys, Google sign-in, Turnstile), the domain services, mail, media storage, moderation, reports, notifications and console commands. The frontend stayed the same apart from replacing the generated Wayfinder route helpers with static TypeScript helpers.

Behaviour is meant to match the PHP version, but the frameworks differ in places. For example, `laravel-rust` queues transactional mail where the PHP app sent the verification e-mail synchronously, so the image now runs a queue worker next to the web server.

The migration is not finished. The PHP suite had 63 test files and the Rust backend currently has 13 tests; the local test runner and parts of the documentation still target PHP. The ordered follow-up work (porting the test runner, restoring coverage, auditing behaviour differences, then measuring before optimising) is in [docs/BACKLOG.md](docs/BACKLOG.md#after-the-laravel-rust-migration), and the migration notes are at the top of [docs/STATUS.md](docs/STATUS.md).

## Running locally

Requirements: Rust 1.99 or newer, Node.js 22 and npm.

```bash
cp .env.example .env
npm ci
npm run build                                  # client bundle and SSR bundle
cargo run --bin workbine -- key:generate       # writes APP_KEY to .env
cargo run --bin workbine -- migrate --force    # creates database/database.sqlite
cargo run --bin workbine -- serve --host 127.0.0.1 --port 8000
```

Open http://127.0.0.1:8000. For server-side rendering, set `INERTIA_SSR=true` in `.env` and start `node bootstrap/ssr/app.js` in a second terminal. Mail goes to the log by default; uploads, Google sign-in, Turnstile and Resend stay disabled until their variables in `.env.example` are filled in.

Checks used before merging:

```bash
npm run types:check && npm run check && npm run build
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Documentation

- [docs/STATUS.md](docs/STATUS.md): current state, migration notes and release history
- [docs/BACKLOG.md](docs/BACKLOG.md): development queue
- [docs/DESIGN.md](docs/DESIGN.md): interface direction and interaction patterns
- [docs/REPUTATION.md](docs/REPUTATION.md): how impact and reputation are counted
- [docs/RICH-TEXT.md](docs/RICH-TEXT.md), [docs/MEDIA.md](docs/MEDIA.md), [docs/EMAIL.md](docs/EMAIL.md), [docs/MODERATION.md](docs/MODERATION.md): feature notes
- [docs/TESTING.md](docs/TESTING.md), [docs/BROWSER-FLOWS.md](docs/BROWSER-FLOWS.md), [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md): testing and release process
- [AGENTS.md](AGENTS.md): rules for contributors and coding agents

## Product details

A topic is a subject such as `Automating product imports for an online store`, not necessarily a question. A person can publish it together with their own method, explaining the steps, context and result, or start with just the topic to invite approaches. Both options use the same creation form. Other people can publish alternative methods, report their own outcomes and share evidence. Profiles show clickable impact indicators backed by real saves and reported outcomes. A secondary reputation breakdown counts eligible support using explicit limits; thanks, voting and leaderboards are not implemented. See [docs/REPUTATION.md](docs/REPUTATION.md).

### Core idea

`Topic -> Methods -> Real experiences -> Evidence -> Reputation`

The product prioritizes practical experience, freshness, credibility, and helpfulness over simple popularity.

Methods have individual shareable pages. Topic pages show ten short method previews
per page, keeping long contributions out of the listing payload. Experiences and
outcome filters live directly below each method, with an inline response editor.

### Member profiles

Public profiles use `/members/{username}`. Usernames are assigned automatically and can be changed in Profile settings. Each member has one current username; previous usernames are available for reuse. Legacy numeric links redirect to the current profile.

## Current production handoff

Start with [docs/STATUS.md](docs/STATUS.md) for the dated production state, owner
decisions, completed releases and validation evidence.
The repository includes shared collapsible navigation, protected tried methods,
recoverable dated-note retries and reusable browser scenarios. See
[shared navigation](docs/SHARED-NAVIGATION.md) and the
[browser inventory](docs/BROWSER-FLOWS.md) before repeating completed work. Production
runs through Docker/Dokploy; images use Cloudflare R2 and the public media domain.

The profile-photo upload/delete/upload flow, R2 cleanup and public cache
delivery were verified on 2026-09-11. Production uploads are enabled; the disabled
default in `.env.example` is for installations awaiting configuration.
See [docs/MEDIA.md](docs/MEDIA.md) for the media runbook. This repository is public;
deployment account details, internal audit results and operational follow-up are
maintained privately outside the checkout as described in [AGENTS.md](AGENTS.md).

## Testing

Use `bash tools/test-local.sh` when a usable local Docker runner is available.
Without one, explicitly request CI and UI preview by workflow dispatch or by
adding `run-remote-checks` to a same-repository PR. Ordinary pushes do not start
tests. Remove and re-add the label after changes, then verify both runs against
the current PR head and review the screenshots before merging. See
[testing instructions](docs/TESTING.md) for the full release gate.

`main` deploys to staging automatically; production receives the same image after
the owner approves it in GitHub Actions. See [deployment](docs/DEPLOYMENT.md).
The unattended coding agent remains cancelled.
The owner-authorized daily media cleanup is application maintenance and does not
enable unattended development.
