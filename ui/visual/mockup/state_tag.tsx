import { Icon } from '#shell/icons.tsx';
import type { Project } from '#ui/visual/mockup/inventory.ts';
import { useTexts } from '#ui/visual/mockup/texts.ts';

export function StateTag({ state }: Readonly<{ state: Project['state'] }>) {
	const texts = useTexts();
	if (state === null) return null;
	return state === 'ready' ? (
		<span className="tag state-tag tone-ok">
			<Icon name="running" />
			{texts.ready}
		</span>
	) : (
		<span className="tag state-tag tag-idle">{texts.toConfigure}</span>
	);
}
