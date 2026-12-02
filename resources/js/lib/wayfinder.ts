import type { Method, UrlMethodPair } from '@inertiajs/core';

export type RouteHelper = {
    (): UrlMethodPair;
    url: () => string;
    form: () => { action: string; method: Method };
};

export function routeHelper(url: string, method: Method = 'get'): RouteHelper {
    const fn = (): UrlMethodPair => ({ url, method });
    fn.url = () => url;
    fn.form = () => ({ action: url, method });
    return fn;
}
