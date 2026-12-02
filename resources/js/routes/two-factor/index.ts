import { routeHelper } from '@/lib/wayfinder';

export const enable = routeHelper('/user/two-factor-authentication', 'post');
export const disable = routeHelper('/user/two-factor-authentication', 'delete');
export const confirm = routeHelper(
    '/user/confirmed-two-factor-authentication',
    'post',
);
export const qrCode = routeHelper('/user/two-factor-qr-code', 'get');
export const secretKey = routeHelper('/user/two-factor-secret-key', 'get');
export const recoveryCodes = routeHelper(
    '/user/two-factor-recovery-codes',
    'get',
);
export const regenerateRecoveryCodes = routeHelper(
    '/user/two-factor-recovery-codes',
    'post',
);
