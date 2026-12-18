import type { ReactNode } from 'react';

const PATHS = {
	search: (
		<>
			<circle cx="7" cy="7" r="4.5" />
			<path d="M10.5 10.5L14 14" />
		</>
	),
	refresh: <path d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9M13.5 2.5v3.2h-3.2" />,
	dot: <circle cx="8" cy="8" r="5" fill="currentColor" />,
	pulse: <path d="M2 8h3l2-4 2 8 2-4h3" />,
	chevron: <path d="M6 4l4 4-4 4" />,
	database: (
		<>
			<ellipse cx="8" cy="3.8" rx="5" ry="1.8" />
			<path d="M3 3.8v8.4c0 1 2.2 1.8 5 1.8s5-.8 5-1.8V3.8M3 8c0 1 2.2 1.8 5 1.8s5-.8 5-1.8" />
		</>
	),
} satisfies Record<string, ReactNode>;

export function Icon({ name }: Readonly<{ name: keyof typeof PATHS }>) {
	return (
		<svg className={`icon icon-${name}`} viewBox="0 0 16 16" aria-hidden="true">
			{PATHS[name]}
		</svg>
	);
}
