import { routeHelper } from '@/lib/wayfinder';

export const home = routeHelper('/', 'get');
export const dashboard = routeHelper('/dashboard', 'get');
export const login = routeHelper('/login', 'get');
export const register = routeHelper('/register', 'get');
export const logout = routeHelper('/logout', 'post');
