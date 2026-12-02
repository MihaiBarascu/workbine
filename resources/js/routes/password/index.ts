import { routeHelper } from '@/lib/wayfinder';

export const request = routeHelper('/forgot-password', 'get');
export const email = routeHelper('/forgot-password', 'post');
export const update = routeHelper('/reset-password', 'post');
