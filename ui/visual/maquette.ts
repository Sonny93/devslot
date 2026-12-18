/** Values of the mock-up: its rules `.ds` (dark) and `.ds.light`. */

export const MOCKUP_COLORS = {
	light: {
		page: '#f4f5f8',
		side: '#fafbfc',
		surface: '#ffffff',
		text: '#12141a',
		muted: '#3f4553',
		subtle: '#5b6272',
		rule: '#e4e6ec',
		primary: '#4f46e5',
		green: '#15803d',
		orange: '#a16207',
		red: '#b91c1c',
		redSoft: '#fef2f2',
		selected: '#eef2ff',
		focus: '#6366f1',
		overlay: '#ffffff',
		strongRule: '#cdd1da',
	},
	dark: {
		page: '#0e1015',
		side: '#12151b',
		surface: '#161a22',
		text: '#e8eaf0',
		muted: '#b4bac8',
		subtle: '#8d95a8',
		rule: '#252a36',
		primary: '#5b5bd6',
		green: '#4ade80',
		orange: '#fbbf24',
		red: '#f87171',
		redSoft: 'rgba(239, 68, 68, 0.12)',
		selected: 'rgba(99, 102, 241, 0.16)',
		focus: '#818cf8',
		overlay: '#1b2029',
		strongRule: '#363d4e',
	},
} as const;

export type Theme = keyof typeof MOCKUP_COLORS;
export type ColorName = keyof (typeof MOCKUP_COLORS)['light'];

export const MOCKUP_GEOMETRY = {
	sidebarWidth: 252,
	panelWidth: 360,
	searchWidth: 300,
	badgeSize: 30,
	mainPadding: '24px 28px',
	titleSize: '22px',
	titleLineHeight: '30px',
	titleWeight: '600',
	baseSize: '14px',
	baseLineHeight: '20px',
	controlHeight: 32,
	controlRadius: '8px',
	panelRadius: '12px',
} as const;

export const WIDTHS = [1440, 1280, 1100, 1024, 768, 500, 390] as const;
