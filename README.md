# Workbine

Workbine is a community-driven platform for discovering how people actually do things in practice.

Live at [workbine.com](https://workbine.com).

| Topic with shared methods                                                   | Method page                                                        |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| ![Topic page listing the methods people shared](docs/screenshots/topic.png) | ![Method page with the full approach](docs/screenshots/method.png) |

A topic is a subject such as `Automating product imports for an online store`, not necessarily a question. A person can publish it together with their own method, explaining the steps, context and result, or start with just the topic to invite approaches. Both options use the same creation form. Other people can publish alternative methods, report their own outcomes and share evidence. Profiles show clickable impact indicators backed by real saves and reported outcomes. A secondary reputation breakdown counts eligible support using explicit limits; thanks, voting and leaderboards are not implemented. See [docs/REPUTATION.md](docs/REPUTATION.md).

## Core idea

`Topic -> Methods -> Real experiences -> Evidence -> Reputation`

The product prioritizes practical experience, freshness, credibility, and helpfulness over simple popularity.

Methods have individual shareable pages. Topic pages show ten short method previews
per page, keeping long contributions out of the listing payload. Experiences and
outcome filters live directly below each method, with an inline response editor.

## Member profiles

Public profiles use `/members/{username}`. Usernames are assigned automatically and can be changed in Profile settings. Each member has one current username; previous usernames are available for reuse. Legacy numeric links redirect to the current profile.

## Stack

Laravel Rust (`laravel-rust` 0.1) + React 19 + Inertia 3 + TypeScript + PostgreSQL.

Production uses PostgreSQL through environment variables. Local setup and CI keep Laravel's lightweight SQLite defaults.

The application is intentionally kept as a single deployable monolith for fast product iteration. A Dockerfile and `/up` health check are included for Dokploy deployment.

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
