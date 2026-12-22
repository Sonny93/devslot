import { CopyTextButton } from '#instances/panel/copy_text_button.tsx';
import { useTexts } from '#ui/visual/mockup/texts.ts';

type CommandBoxProps = {
	command: string;
	/** What the command is about, for screen readers. */
	name: string;
};

export function CommandBox({ command, name }: Readonly<CommandBoxProps>) {
	const texts = useTexts();

	return (
		<div className="command">
			<code className="mono" data-may-break="path">
				{command}
			</code>
			<CopyTextButton text={command} subject={texts.commandSubject(name)} />
		</div>
	);
}
