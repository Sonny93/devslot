import { useLingui } from '@lingui/react/macro';
import { useEffect, useRef } from 'react';

import { lineToneOf } from '#logs/logs.ts';

/** The lines as text, the last one in sight. */
export function JournalLines({
	name,
	lines,
}: Readonly<{ name: string; lines: readonly string[] }>) {
	const { t } = useLingui();
	const boxRef = useRef<HTMLElement>(null);

	useEffect(() => {
		const box = boxRef.current;
		if (box) box.scrollTop = box.scrollHeight;
	}, [lines]);

	return (
		<section
			ref={boxRef}
			className="log mono"
			aria-label={t`Log of ${name}`}
			// oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- scrolls: the keyboard must reach it
			tabIndex={0}
			data-scroll-container=""
			data-may-break="log"
		>
			{lines.map((line, position) => (
				<p
					/* The lines of one read never move: their position names them. */
					key={`${position}:${line}`}
					className={`log-line log-line-${lineToneOf(line) ?? 'plain'}`}
				>
					{line}
				</p>
			))}
		</section>
	);
}
