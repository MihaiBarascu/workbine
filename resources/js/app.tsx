import { createInertiaApp } from '@inertiajs/react';
import { Toaster } from '@/components/ui/sonner';
import { TooltipProvider } from '@/components/ui/tooltip';
import { initializeTheme } from '@/hooks/use-appearance';
import AppLayout from '@/layouts/app-layout';
import AuthLayout from '@/layouts/auth-layout';
import SettingsLayout from '@/layouts/settings/layout';

const appName = import.meta.env.VITE_APP_NAME || 'Workbine';

void createInertiaApp({
    title: (title) => (title ? `${title} - ${appName}` : appName),
    // The Rust response already formats its title. Page components set the client title.
    serverHead: ({ props }) =>
        Array.isArray(props.head)
            ? props.head.filter((tag: string) => !tag.startsWith('<title '))
            : [],
    layout: (name) => {
        switch (true) {
            case name === 'welcome' ||
                name.startsWith('topics/') ||
                name.startsWith('legal/') ||
                name.startsWith('errors/') ||
                name.startsWith('members/') ||
                name.startsWith('saved/') ||
                name.startsWith('notifications/') ||
                name.startsWith('reports/') ||
                name.startsWith('moderation/') ||
                name.startsWith('community/'):
                return null;
            case name.startsWith('auth/'):
                return AuthLayout;
            case name.startsWith('settings/'):
                return SettingsLayout;
            default:
                return AppLayout;
        }
    },
    strictMode: true,
    withApp(app) {
        return (
            <TooltipProvider delayDuration={0}>
                {app}
                <Toaster />
            </TooltipProvider>
        );
    },
    progress: {
        color: '#315ed7',
    },
});

initializeTheme();
