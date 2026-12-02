# Transactional email

Workbine uses Laravel's Resend transport and the `resend/resend-php` SDK for
password recovery and email confirmation. Fresh installations keep
`MAIL_MAILER=log` until a delivery provider is configured.

Set these runtime environment variables in the deployment platform, using your
own verified sending domain and API key:

```dotenv
MAIL_MAILER=resend
RESEND_API_KEY=YOUR_RESEND_API_KEY
MAIL_FROM_ADDRESS=no-reply@mail.example.com
MAIL_FROM_NAME=Workbine
```

Verify the exact sending domain in Resend using its supplied DNS records. A
dedicated subdomain can separate transactional sending from future marketing.
The API key must allow sending from that domain. SMTP credentials are unnecessary
when using the Resend API transport. Keep the key in deployment secrets only.

Saved environment changes take effect in the next deployment. Since the Laravel
Rust migration, mail is queued on `QUEUE_CONNECTION=database` and delivered by the
`queue-worker` Supervisor program (`workbine queue:work`) inside the same
container. If the worker is not running, messages stay in the `jobs` table and
nothing is sent; `failed_jobs` holds deliveries that exhausted their attempts.

Accounts use Laravel/Fortify's standard `MustVerifyEmail` contract, registration
notification, signed expiring links, authenticated confirmation and throttled
resending. Email/password registration sends a confirmation automatically.
Changing the email in Profile settings requires the current password, clears
verification and sends a new link. A previously verified address receives a notice
that does not reveal the new one. Each account can change its email three times
per hour. Members who have only used Google sign-in set a password through password
recovery first.
Google-created accounts use Google's verified email and receive no confirmation.

The standard `verified` middleware protects contribution and saved-topic routes.
Browsing, Profile settings, password/security settings, account deletion and
logout remain accessible before confirmation. Existing unverified members must
confirm before their next protected action; their content is retained. The old
`COMMUNITY_EMAIL_VERIFICATION_ENABLED` variable is no longer used and can be
removed from deployment settings.

One account is retained per email. Duplicate registration does not replace an
existing account; the form links to login and standard password recovery. A
mailbox owner can reset the password of a preclaimed unverified account, which
revokes previous sessions and removes previously enrolled login credentials.
Using the emailed reset link also confirms the email, since it proves control of
the mailbox. Google does not silently link to an unverified local account; the
login page explains the reset step next to the Google button. No separate
account-claim protocol is introduced.

After deployment, use an owner-controlled account to request a confirmation and
a password-reset email. Check the sender, delivery in Resend and the receiving
inbox, and verify that both links use the application's public HTTPS URL and
complete their respective flows. Automated tests use isolated data and mocked
delivery; they do not prove production DNS, credentials or inbox delivery.

References: [Resend Laravel integration](https://resend.com/laravel) and
[domain verification](https://resend.com/docs/dashboard/domains/introduction).

[Laravel email verification](https://laravel.com/docs/13.x/verification) describes
the standard contract, notification and middleware used here.
