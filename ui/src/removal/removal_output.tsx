import { useLingui } from '@lingui/react/macro';

/** What the command wrote, when a preview or a removal failed. */
export function RemovalOutput({ output }: Readonly<{ output: string }>) {
	const { t } = useLingui();

	return (
		<section
			className="log mono"
			aria-label={t`Output of the command`}
			// oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- scrolls: the keyboard must reach it
			tabIndex={0}
			data-scroll-container=""
			data-may-break="log"
		>
			<pre>{output}</pre>
		</section>
	);
}
