import { Trans } from '@lingui/react/macro';

import { CommandBox } from '#projects/command_box.tsx';
import type { Checkout } from '#projects/types.ts';
import { shellWord } from '#removal/sentences.ts';
import { Icon } from '#shell/icons.tsx';

type RepairProps = { path: string; name: string };

/** The command that mends a worktree which was moved. */
function Repair({ path, name }: Readonly<RepairProps>) {
	return (
		<>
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
		</>
	);
}

/** No command: it could take the registration from the other worktree. */
function NoRepair({ owner }: Readonly<{ owner: string }>) {
	return (
		<p>
			<Trans>
				This folder names the same record as the worktree{' '}
				<span className="mono" data-may-break="path">
					{owner}
				</span>
				. A repair could take that worktree’s registration, so none is offered.
				It may hold work in progress.
			</Trans>
		</p>
	);
}

/** Why nothing is offered for this folder, and what may mend it. */
export function BrokenLinkNote({
	checkout,
	name,
}: Readonly<{ checkout: Checkout; name: string }>) {
	const { path, record_owner: owner } = checkout;

	return (
		<div className="row-note row-note-warn">
			<Icon name="foreign" />
			<div className="note-text">
				{owner === undefined ? (
					<Repair path={path} name={name} />
				) : (
					<NoRepair owner={owner} />
				)}
			</div>
		</div>
	);
}
