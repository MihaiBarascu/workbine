import { randomUUID } from 'node:crypto';
import { expect, test, type Page } from '@playwright/test';

const validPassword = 'workbine-preview-only';

function registrationFields(page: Page) {
    return {
        name: page.getByLabel('Name', { exact: true }),
        email: page.getByLabel('Email address', { exact: true }),
        password: page.getByLabel('Password', { exact: true }),
        confirmation: page.getByLabel('Confirm password', { exact: true }),
        submit: page.getByRole('button', { name: 'Create account', exact: true }),
    };
}

test('signup shows field validation and allows a corrected submission', async ({
    page,
}) => {
    const email = `registration-${randomUUID()}@example.test`;
    await page.goto('/register');
    const fields = registrationFields(page);
    await fields.name.fill('Preview Signup');
    await fields.email.fill(email);
    await fields.password.fill('short');
    await fields.confirmation.fill('short');
    await fields.submit.click();

    await expect(fields.password).toHaveAccessibleDescription(
        'Password must be at least 8 characters.',
    );
    await expect(fields.password).toHaveValue('');
    await expect(fields.confirmation).toHaveValue('');
    await expect(fields.name).toHaveValue('Preview Signup');
    await expect(fields.email).toHaveValue(email);

    await fields.password.fill(validPassword);
    await fields.confirmation.fill(validPassword);
    await fields.submit.click();
    await expect(page).toHaveURL(/\/topics$/);
    await page.goto('/topics/create');
    await expect(page).toHaveURL(/\/email\/verify$/);
    await expect(
        page.getByRole('heading', { name: 'Confirm your email' }),
    ).toBeVisible();
});

test('signup stays on the form when the server returns a generic 422', async ({
    page,
}) => {
    await page.goto('/register');
    const registration = JSON.parse(
        (await page.locator('script[data-page="app"]').textContent()) ?? '',
    );
    await page.route('**/register', async (route) => {
        if (route.request().method() !== 'POST') return route.continue();

        await route.fulfill({
            status: 422,
            headers: { 'x-inertia': 'true' },
            json: {
                ...registration,
                component: 'errors/show',
                props: { ...registration.props, error: { status: 422 } },
            },
        });
    });
    const fields = registrationFields(page);
    await fields.name.fill('Preview Retry');
    await fields.email.fill('preview-retry@example.test');
    await fields.password.fill(validPassword);
    await fields.confirmation.fill(validPassword);
    await fields.submit.click();

    await expect(page.getByRole('alert')).toHaveText(
        'Please check your details, re-enter your password, and try again.',
    );
    await expect(page).toHaveURL(/\/register$/);
    await expect(fields.name).toHaveValue('Preview Retry');
    await expect(fields.email).toHaveValue('preview-retry@example.test');
    await expect(fields.password).toHaveValue('');
    await expect(fields.confirmation).toHaveValue('');
    await expect(fields.submit).toBeEnabled();
});
