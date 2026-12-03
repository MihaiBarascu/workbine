import { Head, useForm } from '@inertiajs/react';
import { useCallback, useState, type FormEvent } from 'react';
import InputError from '@/components/input-error';
import PasswordInput from '@/components/password-input';
import TextLink from '@/components/text-link';
import Turnstile from '@/components/turnstile';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Spinner } from '@/components/ui/spinner';
import { login } from '@/routes';
import { store } from '@/routes/register';
import { request as requestPasswordReset } from '@/routes/password';

type Props = {
    passwordRules: string;
    turnstileSiteKey: string | null;
    previousName: string;
    previousEmail: string;
};

const emptySecrets = {
    password: '',
    password_confirmation: '',
    'cf-turnstile-response': '',
};

export default function Register({
    passwordRules,
    turnstileSiteKey,
    previousName,
    previousEmail,
}: Props) {
    const { data, errors, setData, post, processing, clearErrors } = useForm({
        name: previousName,
        email: previousEmail,
        ...emptySecrets,
    });
    const [verificationAttempt, setVerificationAttempt] = useState(0);
    const [requestError, setRequestError] = useState('');
    const setTurnstileToken = useCallback(
        (token: string) => setData('cf-turnstile-response', token),
        [setData],
    );

    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const values = new FormData(event.currentTarget);
        const text = (field: string) => {
            const value = values.get(field);
            return typeof value === 'string' ? value : '';
        };
        setData({
            name: text('name'),
            email: text('email'),
            password: text('password'),
            password_confirmation: text('password_confirmation'),
            'cf-turnstile-response': data['cf-turnstile-response'],
        });
        setRequestError('');
        post(store.url(), {
            onHttpException: (response) => {
                if (response.status !== 422) return;

                clearErrors();
                setRequestError(
                    'Please check your details, re-enter your password, and try again.',
                );
                return false;
            },
            onFinish: () => {
                setData((current) => ({ ...current, ...emptySecrets }));
                setVerificationAttempt((value) => value + 1);
            },
        });
    }

    return (
        <>
            <Head title="Register" />

            <div className="flex flex-col gap-6">
                <p className="text-muted-foreground text-sm leading-6">
                    By creating an account, you agree to the{' '}
                    <TextLink href="/terms">Terms</TextLink>. Read how we use
                    information in our{' '}
                    <TextLink href="/privacy">Privacy notice</TextLink>.
                </p>
                <Button asChild variant="outline" className="w-full">
                    <a href="/auth/google">Continue with Google</a>
                </Button>

                <div className="relative">
                    <div className="absolute inset-0 flex items-center">
                        <span className="border-border w-full border-t" />
                    </div>
                    <div className="relative flex justify-center text-xs uppercase">
                        <span className="bg-card text-muted-foreground px-2">
                            or create with email
                        </span>
                    </div>
                </div>

                <form
                    {...store.form()}
                    onSubmit={submit}
                    inert={processing}
                    className="flex flex-col gap-6"
                >
                    <div className="grid gap-6">
                        <div className="grid gap-2">
                            <Label htmlFor="name">Name</Label>
                            <Input
                                id="name"
                                type="text"
                                required
                                autoFocus
                                autoComplete="name"
                                name="name"
                                placeholder="Full name"
                                value={data.name}
                                onChange={(event) =>
                                    setData('name', event.target.value)
                                }
                                aria-invalid={Boolean(errors.name)}
                                aria-describedby={
                                    errors.name
                                        ? 'register-name-error'
                                        : undefined
                                }
                            />
                            <InputError
                                id="register-name-error"
                                message={errors.name}
                                className="mt-2"
                            />
                        </div>

                        <div className="grid gap-2">
                            <Label htmlFor="email">Email address</Label>
                            <Input
                                id="email"
                                type="email"
                                required
                                autoComplete="email"
                                name="email"
                                placeholder="email@example.com"
                                value={data.email}
                                onChange={(event) =>
                                    setData('email', event.target.value)
                                }
                                aria-invalid={Boolean(errors.email)}
                                aria-describedby={
                                    errors.email
                                        ? 'register-email-error'
                                        : undefined
                                }
                            />
                            <InputError
                                id="register-email-error"
                                message={errors.email}
                            />
                            {errors.email && (
                                <p className="text-muted-foreground text-sm">
                                    Already used this address?{' '}
                                    <TextLink href={login()}>Log in</TextLink>{' '}
                                    or{' '}
                                    <TextLink href={requestPasswordReset()}>
                                        reset your password
                                    </TextLink>{' '}
                                    to recover access.
                                </p>
                            )}
                        </div>

                        <div className="grid gap-2">
                            <Label htmlFor="password">Password</Label>
                            <PasswordInput
                                id="password"
                                required
                                autoComplete="new-password"
                                name="password"
                                placeholder="Password"
                                passwordrules={passwordRules}
                                value={data.password}
                                onChange={(event) =>
                                    setData('password', event.target.value)
                                }
                                aria-invalid={Boolean(errors.password)}
                                aria-describedby={
                                    errors.password
                                        ? 'register-password-error'
                                        : undefined
                                }
                            />
                            <InputError
                                id="register-password-error"
                                message={errors.password}
                            />
                        </div>

                        <div className="grid gap-2">
                            <Label htmlFor="password_confirmation">
                                Confirm password
                            </Label>
                            <PasswordInput
                                id="password_confirmation"
                                required
                                autoComplete="new-password"
                                name="password_confirmation"
                                placeholder="Confirm password"
                                passwordrules={passwordRules}
                                value={data.password_confirmation}
                                onChange={(event) =>
                                    setData(
                                        'password_confirmation',
                                        event.target.value,
                                    )
                                }
                                aria-invalid={Boolean(
                                    errors.password_confirmation,
                                )}
                                aria-describedby={
                                    errors.password_confirmation
                                        ? 'register-confirmation-error'
                                        : undefined
                                }
                            />
                            <InputError
                                id="register-confirmation-error"
                                message={errors.password_confirmation}
                            />
                        </div>

                        {turnstileSiteKey !== null && (
                            <div className="grid gap-2">
                                <Turnstile
                                    siteKey={turnstileSiteKey}
                                    resetKey={verificationAttempt}
                                    onToken={setTurnstileToken}
                                />
                                <input
                                    type="hidden"
                                    name="cf-turnstile-response"
                                    value={data['cf-turnstile-response']}
                                />
                                <InputError
                                    role="alert"
                                    message={errors['cf-turnstile-response']}
                                />
                            </div>
                        )}

                        <InputError role="alert" message={requestError} />

                        <Button
                            type="submit"
                            disabled={
                                processing ||
                                (turnstileSiteKey !== null &&
                                    !data['cf-turnstile-response'])
                            }
                            className="mt-2 w-full"
                            data-test="register-user-button"
                        >
                            {processing && <Spinner />}
                            Create account
                        </Button>
                        <p className="text-muted-foreground text-sm">
                            We’ll email you a confirmation link before you can
                            publish or save topics.
                        </p>
                    </div>

                    <div className="text-muted-foreground text-center text-sm">
                        Already have an account?{' '}
                        <TextLink href={login()} tabIndex={6}>
                            Log in
                        </TextLink>
                    </div>
                </form>
            </div>
        </>
    );
}

Register.layout = {
    title: 'Create an account',
    description: 'Continue with Google or enter your details below',
};
