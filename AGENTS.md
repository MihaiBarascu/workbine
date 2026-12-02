# Workbine AI Development Guide

Read this file together with `README.md` and `docs/STATUS.md` before changing the project.
The backend was migrated from PHP to Laravel Rust on 2026-12-02; start with the
migration notes at the top of `docs/STATUS.md` and the follow-up list in `docs/BACKLOG.md`.

## Product direction

Workbine is a community product for practical knowledge: people share topics and the methods that actually worked for them.

Core model:

`Topic -> Methods -> Real experiences -> Evidence -> Reputation`

The product should feel like getting useful advice from a practical friend, not like reading SEO content or using a generic admin dashboard.

## Product principles

- Keep the product simple and useful before adding complexity.
- Prefer real human experience, context, evidence and freshness over popularity.
- Do not create parent/child topic hierarchies.
- A Topic is an independent subject, not necessarily a question. People can publish it with their own first method or without one to invite approaches. Treat both starting points equally.
- A Method is a concrete approach that worked for someone or is clearly attributed to another source.
- Avoid building admin panels until repeated operational needs justify one.
- Do not overbuild voting, reputation, moderation or recommendation systems before the core Topic -> Method flow is solid.
- UI should look like a modern community/product experience, not a Laravel starter dashboard.

## Stack

- Laravel Rust (`laravel-rust` 0.1, Tokio + Axum)
- React 19
- Inertia 3
- TypeScript
- PostgreSQL (SQLite in local tests)
- Tailwind / shadcn components
- Resend transactional mail
- Cloudflare R2 S3-compatible media storage
- Docker deployment on Dokploy

Keep the application as one monolith unless there is a concrete reason to split it.

## Development workflow

- Work in feature branches.
- Run `bash tools/test-local.sh` before merging to `main` when a local Docker environment is available. Do not also request GitHub Actions from that environment. `--quick` skips the browser flows and is enough only for changes that cannot affect rendered pages or navigation; see docs/TESTING.md.
- Use explicitly requested GitHub checks only for sessions without a usable local test runner; see docs/TESTING.md. Dispatch and the `run-remote-checks` PR-label event are supported.
- `main` is the release branch. GitHub Actions builds one image per commit, deploys it to staging and promotes it to production after the owner's approval; see docs/DEPLOYMENT.md.
- The server never builds from source. Roll back by redeploying an earlier published revision, not by editing Dokploy.
- Never commit secrets or production `.env` values.
- Generated Wayfinder routes/actions are not committed; generate them before frontend checks/builds.
- Keep migrations safe for an already deployed PostgreSQL database.

## Choose the test environment before working

- If you can execute commands with a usable local Docker/Compose runtime, run `bash tools/test-local.sh` in the checkout. This includes the project server and other capable development environments. Do not also request GitHub Actions for the same work.
- Without a usable local runner, explicitly request `ci.yml` and `ui-preview.yml` for the feature branch. Use workflow dispatch when available. Otherwise add `run-remote-checks` to a same-repository PR using the connected label action. This maintained label-only trigger is the owner-requested remote alternative; ordinary pushes and PR creation do not start tests.
- After changing code, remove and re-add the label to request tests for the new head, or dispatch both workflows again. Keeping a label on the PR does not test later pushes. Check the actual run SHA and checkout log; an old rerun still tests old source.
- If neither dispatch nor label management is available, ask the owner to start the workflows. Do not create temporary push-triggered workflows to work around a missing tool.
- A failed local test is a problem to fix locally, not a reason to start remote tests. If the local runtime cannot be made available, explain the blocker before using the remote fallback.
- Read [docs/TESTING.md](docs/TESTING.md) for commands, branch selection, result verification and handoff requirements. This policy takes precedence over historical release notes mentioning mandatory GitHub head checks.
- A push, label or PR never proves tests passed. Record the source revision, actual checks and outcomes. Retest changed code before merging; never claim an unexecuted check passed.

## Quality checks

Before merging meaningful changes, verify:

- frontend build
- frontend formatting/lint
- TypeScript
- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test`

The local runner still targets the removed PHP stack until item 1 in
[docs/BACKLOG.md](docs/BACKLOG.md#after-the-laravel-rust-migration) is done; run
the commands above directly meanwhile and record exactly which ones ran.

Use the local test runner as the normal release gate. GitHub workflows provide the equivalent checks only on explicit request when no local runner is available. Review browser flow results and screenshots for interface changes.

## Production

Production domain: `https://workbine.com`

The application is deployed through Docker/Dokploy with Cloudflare handling public HTTPS. Consult the private operational handoff before changing deployment configuration.

Do not expose or commit Google OAuth secrets, APP_KEY, database credentials or tunnel credentials.

## Public repository and private handoff

This GitHub repository is public. Keep public documentation focused on product
behavior, architecture, generic configuration and reproducible development checks.
Never commit credentials, production environment files, cloud account identifiers,
internal addresses, deployment inventories, customer activity, production logs,
database dumps or screenshots containing private data. Keep operational account,
billing, capacity, recovery and incident notes outside the checkout. Review staged
changes and PR text for exposure before pushing; deleting sensitive material in a
later commit does not remove it from Git history.

A local private handoff may be available at
`../workbine-private/AGENT_HANDOFF.md`. Read it when available for operational
context; never copy its contents into public files, issues, PRs or test artifacts.
It is a local note, not a portable backup. If it is unavailable, use the public
STATUS for product state and request only the operational information needed for
the task, without asking for secrets in chat.

Use placeholders in configuration examples. `.gitignore` reduces accidental
staging but is not a secret scanner and does not protect already tracked files.
If an actual credential was published, treat it as exposed and coordinate its
revocation/rotation; a documentation edit alone is not remediation.
