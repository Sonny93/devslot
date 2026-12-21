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
	layers: <path d="M8 2l6 3.2L8 8.4 2 5.2zM2 8l6 3.2L14 8M2 10.8L8 14l6-3.2" />,
	database: (
		<>
			<ellipse cx="8" cy="3.8" rx="5" ry="1.8" />
			<path d="M3 3.8v8.4c0 1 2.2 1.8 5 1.8s5-.8 5-1.8V3.8M3 8c0 1 2.2 1.8 5 1.8s5-.8 5-1.8" />
		</>
	),
	running: (
		<>
			<circle cx="8" cy="8" r="6.5" />
			<path d="M5 8.2l2 2 4-4.2" />
		</>
	),
	stopped: (
		<>
			<circle cx="8" cy="8" r="6.5" />
			<rect x="5.8" y="5.8" width="4.4" height="4.4" />
		</>
	),
	failed: (
		<>
			<circle cx="8" cy="8" r="6.5" />
			<path d="M5.8 5.8l4.4 4.4M10.2 5.8l-4.4 4.4" />
		</>
	),
	foreign: (
		<>
			<path d="M8 2l6.5 11.5h-13z" />
			<path d="M8 6.5v3M8 11.6v.1" />
		</>
	),
	info: (
		<>
			<circle cx="8" cy="8" r="6.5" />
			<path d="M8 7.2v4M8 4.8v.1" />
		</>
	),
	more: <path d="M3.5 8h.01M8 8h.01M12.5 8h.01" strokeWidth="2.4" />,
	close: <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />,
	trash: <path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5" />,
	external: (
		<path d="M9 2.5h4.5V7M13.5 2.5L7.5 8.5M11.5 9.5v3a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1h3" />
	),
} satisfies Record<string, ReactNode>;

export type IconName = keyof typeof PATHS;

export function Icon({ name }: Readonly<{ name: IconName }>) {
	return (
		<svg className={`icon icon-${name}`} viewBox="0 0 16 16" aria-hidden="true">
			{PATHS[name]}
		</svg>
	);
}
