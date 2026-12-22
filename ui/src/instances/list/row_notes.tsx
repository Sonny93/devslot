import { notesOf } from '#instances/instance_texts.ts';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';
import { BrokenLinkNote } from '#projects/broken_link_note.tsx';
import { checkoutOfInstance } from '#projects/inventory.ts';
import { Icon } from '#shell/icons.tsx';

/** Why the worktree is kept, why the app failed, who else holds its port. */
export function RowNotes({ instance }: Readonly<{ instance: Instance }>) {
	const { snapshot } = usePage();
	const notes = notesOf(
		instance,
		snapshot.read_at,
		snapshot.listing.kept_worktrees
	);

	const checkout = checkoutOfInstance(snapshot.listing, instance.name);

	return (
		<>
			{checkout?.kind === 'broken_link' && (
				<BrokenLinkNote path={instance.path} name={instance.name} />
			)}
			{notes.map(({ tone, text }) => (
				<p key={tone} className={`row-note row-note-${tone}`}>
					<Icon name={tone === 'kept' ? 'info' : 'foreign'} />
					<span>{text}</span>
				</p>
			))}
		</>
	);
}
