import { Icon } from '#shell/icons.tsx';
import { CommandBox } from '#ui/visual/mockup/command_box.tsx';

type CommandNoteProps = {
	tone: 'kept' | 'warn';
	text: string;
	command: string;
	name: string;
};

export function CommandNote({
	tone,
	text,
	command,
	name,
}: Readonly<CommandNoteProps>) {
	return (
		<div className={`row-note row-note-${tone}`}>
			<Icon name={tone === 'kept' ? 'info' : 'foreign'} />
			<div className="note-text">
				<p>{text}</p>
				<CommandBox command={command} name={name} />
			</div>
		</div>
	);
}
