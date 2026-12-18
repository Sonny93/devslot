/** What the command wrote, when a preview or a removal failed. */
export const RemovalOutput = ({ output }: Readonly<{ output: string }>) => (
	<section
		className="log mono"
		aria-label="Sortie de la commande"
		// oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- scrolls: the keyboard must reach it
		tabIndex={0}
		data-scroll-container=""
		data-may-break="log"
	>
		<pre>{output}</pre>
	</section>
);
