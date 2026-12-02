import { routeHelper } from '@/lib/wayfinder';

export const update = routeHelper('/settings/profile', 'patch');
export const destroy = routeHelper('/settings/profile', 'delete');

export default {
    update,
    destroy,
};
