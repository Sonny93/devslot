import { Trans } from '@lingui/react/macro';

import { CommandBox } from '#projects/command_box.tsx';
import { shellWord } from '#removal/sentences.ts';
import { Icon } from '#shell/icons.tsx';

type BrokenLinkNoteProps = { path: string; name: string };

/** Why nothing is offered for this folder, and what may mend it. */
export function BrokenLinkNote({ path, name }: Readonly<BrokenLinkNoteProps>) {
	return (
		<div className="row-note row-note-warn">
			<Icon name="foreign" />
			<div className="note-text">
				<p>
					<Trans>
						The repository of this worktree cannot be found: moved, deleted, or
						its disk is missing. It may hold work in progress. If it was moved,
						run this from its new location:
					</Trans>
				</p>
				<CommandBox
					command={`git worktree repair ${shellWord(path)}`}
					name={name}
				/>
			</div>
		</div>
	);
}
