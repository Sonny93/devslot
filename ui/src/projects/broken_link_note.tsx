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

/** No command: git could read in the folder another record than devslot. */
function UnclearRepair() {
	return (
		<p>
			<Trans>
				The <code>.git</code> file of this folder does not say plainly which
				worktree it was, so no repair is offered. It may hold work in progress.
			</Trans>
		</p>
	);
}

type RemedyProps = { checkout: Checkout; name: string };

function Remedy({ checkout, name }: Readonly<RemedyProps>) {
	const { path, record_owner: owner, is_repairable: isRepairable } = checkout;
	if (owner !== undefined) return <NoRepair owner={owner} />;
	if (isRepairable === false) return <UnclearRepair />;
	return <Repair path={path} name={name} />;
}

/** Why nothing is offered for this folder, and what may mend it. */
export function BrokenLinkNote({ checkout, name }: Readonly<RemedyProps>) {
	return (
		<div className="row-note row-note-warn">
			<Icon name="foreign" />
			<div className="note-text">
				<Remedy checkout={checkout} name={name} />
			</div>
		</div>
	);
}
