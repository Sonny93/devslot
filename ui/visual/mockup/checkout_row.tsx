import { holdFocus } from '#instances/list/hold_focus.ts';
import { shellWord } from '#removal/sentences.ts';
import { CommandNote } from '#ui/visual/mockup/command_note.tsx';
import { EmptyLeftover } from '#ui/visual/mockup/empty_leftover.tsx';
import { type Checkout, folderNameOf } from '#ui/visual/mockup/inventory.ts';
import { RowContent } from '#ui/visual/mockup/row_content.tsx';
import { useTexts } from '#ui/visual/mockup/texts.ts';
import { UnregisteredRow } from '#ui/visual/mockup/unregistered_row.tsx';

const DEV_FOLDER = '/home/sonny/dev/';

type CheckoutRowProps = {
	checkout: Checkout;
	project: string;
	machine: string;
};

/** A row with nothing to press but a command to copy. */
function ListedOnlyRow({ checkout }: Readonly<{ checkout: Checkout }>) {
	const texts = useTexts();
	const { kind, path } = checkout;
	const name = folderNameOf(path);

	if (kind === 'clone') {
		return (
			<RowContent
				checkout={checkout}
				heading={path.replace(DEV_FOLDER, '')}
				remark={texts.clonesListed}
			/>
		);
	}
	const isBroken = kind === 'broken_link';
	const command = isBroken
		? `git worktree repair ${shellWord(path)}`
		: `ds worktree rm --force ${shellWord(path)}`;
	return (
		<RowContent
			checkout={checkout}
			heading={name}
			note={
				<CommandNote
					tone={isBroken ? 'warn' : 'kept'}
					text={isBroken ? texts.brokenLink : texts.leftoverWithFiles}
					command={command}
					name={name}
				/>
			}
		/>
	);
}

/** A folder of a project that has no instance: its row opens no panel. */
export function CheckoutRow({
	checkout,
	project,
	machine,
}: Readonly<CheckoutRowProps>) {
	if (checkout.kind === 'worktree') {
		return <UnregisteredRow checkout={checkout} project={project} />;
	}
	const isEmptyLeftover = checkout.kind === 'leftover' && checkout.is_empty;
	return (
		<li ref={holdFocus} className="row row-static">
			{isEmptyLeftover ? (
				<EmptyLeftover
					checkout={checkout}
					project={project}
					machine={machine}
				/>
			) : (
				<ListedOnlyRow checkout={checkout} />
			)}
		</li>
	);
}
