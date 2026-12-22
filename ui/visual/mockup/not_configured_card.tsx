import { shellWord } from '#removal/sentences.ts';
import { CommandBox } from '#ui/visual/mockup/command_box.tsx';
import type { Project } from '#ui/visual/mockup/inventory.ts';
import { useTexts } from '#ui/visual/mockup/texts.ts';

export function NotConfiguredCard({ project }: Readonly<{ project: Project }>) {
	const texts = useTexts();

	return (
		<div className="card setup-card">
			<p>{texts.notConfigured}</p>
			<CommandBox
				command={`cd ${shellWord(project.path)} && ds init`}
				name={project.name}
			/>
			<p className="muted-small">{texts.initHelp}</p>
		</div>
	);
}
