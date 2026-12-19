import { Trans } from '@lingui/react/macro';

import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { verbatim } from '#i18n/verbatim.tsx';
import {
	JournalSection,
	NoJournalSection,
} from '#instances/panel/journal_section.tsx';
import { LastActionSection } from '#instances/panel/last_action_section.tsx';
import { MachineFacts } from '#instances/panel/machine_facts.tsx';
import { PanelActions } from '#instances/panel/panel_actions.tsx';
import { PanelSection } from '#instances/panel/panel_section.tsx';
import { PortList } from '#instances/panel/port_list.tsx';
import { RemoveSection } from '#instances/panel/remove_section.tsx';
import { WorkSection } from '#instances/panel/work_section.tsx';
import type { Instance } from '#instances/types.ts';
import { logAvailabilityOf } from '#logs/logs.ts';
import { usePage } from '#page/page_context.ts';
import { useFocusTitleOnRemoval } from '#page/use_keep_focus.ts';

type PanelContentProps = { instance: Instance; isOpen: boolean };

function Journal({ instance, isOpen }: Readonly<PanelContentProps>) {
	const ref = useFocusTitleOnRemoval();
	const availability = logAvailabilityOf(instance);
	if (availability === 'none') {
		return null;
	}
	return (
		<div ref={ref}>
			{availability === 'out_of_devslot' ? (
				<NoJournalSection name={instance.name} />
			) : (
				<JournalSection
					key={instance.name}
					name={instance.name}
					isOpen={isOpen}
				/>
			)}
		</div>
	);
}

export function PanelContent({
	instance,
	isOpen,
}: Readonly<PanelContentProps>) {
	const { snapshot } = usePage();
	const { blockedBy } = useInstanceControls(instance.name);
	const machine = verbatim(snapshot.machine);

	return (
		<div
			className="panel-content"
			aria-busy={blockedBy === 'busy' || undefined}
		>
			<PanelActions instance={instance} />
			<LastActionSection name={instance.name} />
			<WorkSection instance={instance} />
			<Journal instance={instance} isOpen={isOpen} />
			<PanelSection
				title={
					<Trans>
						On <span className="mono">{machine}</span>
					</Trans>
				}
			>
				<MachineFacts instance={instance} />
				<PortList ports={instance.ports} />
			</PanelSection>
			<RemoveSection instance={instance} />
		</div>
	);
}
