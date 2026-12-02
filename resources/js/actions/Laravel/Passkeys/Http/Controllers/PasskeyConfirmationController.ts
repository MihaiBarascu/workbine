import { routeHelper } from '@/lib/wayfinder';

export const index = routeHelper('/passkeys/confirm/options', 'post');
export const store = routeHelper('/passkeys/confirm', 'post');
