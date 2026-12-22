import { useLingui } from '@lingui/react/macro';

import { CopyTextButton } from '#instances/panel/copy_text_button.tsx';
import { hasHiddenCharacter } from '#projects/shell_path.ts';

type CommandBoxProps = {
	command: string;
	/** What the command is about, for screen readers. */
	name: string;
};

/**
 * A command to copy into a terminal. None is offered for a path that holds
 * characters which would hide or reorder what is pasted.
 */
export function CommandBox({ command, name }: Readonly<CommandBoxProps>) {
	const { t } = useLingui();
	if (hasHiddenCharacter(command)) return null;

	return (
		<div className="command">
			<code className="mono" data-may-break="path">
				{command}
			</code>
			<CopyTextButton text={command} subject={t`the command for ${name}`} />
		</div>
	);
}
