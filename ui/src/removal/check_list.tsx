import type { CheckRow } from '#removal/check_rows.ts';

export const CheckList = ({ rows }: Readonly<{ rows: CheckRow[] }>) => (
	<ul className="check-list">
		{rows.map(({ tone, label, text }) => (
			<li key={`${label} ${text}`}>
				<span className={`check-label check-${tone}`}>{label}</span>
				<span data-may-break="log">{text}</span>
			</li>
		))}
	</ul>
);
