export type NavKey = 'home' | 'projects' | 'design-systems' | 'library' | 'usage' | 'settings';

export interface NavItem {
	key: NavKey;
	href: string;
	label: string;
}

export const MAIN_NAV: NavItem[] = [
	{ key: 'home', href: '/', label: 'Home' },
	{ key: 'projects', href: '/projects', label: 'Projects' },
	{ key: 'design-systems', href: '/design-systems', label: 'Design systems' },
	{ key: 'library', href: '/library', label: 'Skills & templates' },
	{ key: 'usage', href: '/usage', label: 'Usage' }
];

/** Which sidebar item is active for a path ("/" only matches exactly). */
export function activeNav(pathname: string): NavKey | null {
	if (pathname === '/' || pathname === '') return 'home';
	if (pathname.startsWith('/settings')) return 'settings';
	const hit = MAIN_NAV.find((n) => n.href !== '/' && pathname.startsWith(n.href));
	return hit ? hit.key : null;
}

/** Routes that fill the whole window (no sidebar). */
export function isFullBleed(pathname: string): boolean {
	return pathname.startsWith('/onboarding') || pathname.startsWith('/studio') || pathname.startsWith('/dev/');
}
