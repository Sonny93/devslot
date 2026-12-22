import { Trans } from '@lingui/react/macro';

import { CommandBox } from '#projects/command_box.tsx';
import { hasHiddenCharacter } from '#projects/shell_path.ts';
import { type RemovalSubject, checkoutIdOf } from '#removal/removal_subject.ts';
import {
	type Blocker,
	forcedRemovalCommandOf,
	previewCommandOf,
	takeBackCommandOf,
	terminalCommandOf,
} from '#removal/sentences.ts';
import { Icon } from '#shell/icons.tsx';

type RemedyProps = {
	path: string;
	subject: RemovalSubject;
	blockers: readonly Blocker[];
};

const TerminalPreview = ({ command }: Readonly<{ command: string }>) => (
	<p>
		<Trans>The same preview in a terminal:</Trans>{' '}
		<code className="mono" data-may-break="path">
			{command}
		</code>
	</p>
);

/** What a leftover needs before its removal can happen. */
function LeftoverRemedy({ path, subject, blockers }: Readonly<RemedyProps>) {
	const id = checkoutIdOf(subject.key) ?? '';
	const isOfAnotherUser = blockers.some(({ code }) => code === 'foreign_owner');
	if (isOfAnotherUser && !hasHiddenCharacter(path)) {
		return (
			<>
				<p>
					<Trans>Take the folder back in a terminal, then come back:</Trans>
				</p>
				<CommandBox command={takeBackCommandOf(path)} name={subject.name} />
			</>
		);
	}
	if (blockers.every(({ code }) => code === 'holds_files')) {
		return (
			<>
				<p>
					<Trans>
						This command lists the files, then asks for confirmation:
					</Trans>
				</p>
				<CommandBox command={forcedRemovalCommandOf(id)} name={subject.name} />
			</>
		);
	}
	return (
		<>
			<p>
				<Trans>Fix the cause in this folder, then come back.</Trans>
			</p>
			<TerminalPreview command={previewCommandOf(id)} />
		</>
	);
}

function Remedy({ path, subject, blockers }: Readonly<RemedyProps>) {
	if (subject.kind === 'leftover') {
		return <LeftoverRemedy path={path} subject={subject} blockers={blockers} />;
	}
	return (
		<>
			<p>
				<Trans>Fix the cause in the worktree, then come back.</Trans>
			</p>
			{path && <TerminalPreview command={terminalCommandOf(path)} />}
		</>
	);
}

export const RefusalBox = (props: Readonly<RemedyProps>) => (
	<div className="refusal-box">
		<Icon name="failed" />
		<div className="note-text">
			<p className="refusal-title">
				<Trans>devslot would refuse this removal</Trans>
			</p>
			<Remedy {...props} />
		</div>
	</div>
);
