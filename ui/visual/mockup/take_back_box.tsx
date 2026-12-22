import { Icon } from '#shell/icons.tsx';
import { CommandBox } from '#ui/visual/mockup/command_box.tsx';
import { folderNameOf } from '#ui/visual/mockup/inventory.ts';
import { useTexts } from '#ui/visual/mockup/texts.ts';

export function TakeBackBox({ path }: Readonly<{ path: string }>) {
	const texts = useTexts();

	return (
		<div className="refusal-box">
			<Icon name="failed" />
			<div className="note-text">
				<p>{texts.takeBack}</p>
				<CommandBox
					command={`sudo chown -R "$USER" ${path}`}
					name={folderNameOf(path)}
				/>
			</div>
		</div>
	);
}
