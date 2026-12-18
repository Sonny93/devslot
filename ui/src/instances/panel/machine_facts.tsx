import { directAddressOf } from '#actions/availability.ts';
import { useInstanceControls } from '#actions/use_instance_controls.ts';
import { formatMemory } from '#format.ts';
import { statusLineOf } from '#instances/instance_texts.ts';
import { CopyTextButton } from '#instances/panel/copy_text_button.tsx';
import { ServicesValue } from '#instances/panel/services_value.tsx';
import { StatusPill } from '#instances/status_pill.tsx';
import type { Instance } from '#instances/types.ts';
import { usePage } from '#page/page_context.ts';

const TRAILING_SLASH = /\/$/;

function AddressValue({ instance }: Readonly<{ instance: Instance }>) {
	const address = directAddressOf(instance);
	if (address === null) {
		return 'aucune';
	}
	return (
		<a
			className="text-link mono"
			href={address}
			target="_blank"
			rel="noopener noreferrer"
			data-may-break="port-target"
		>
			{address.replace(TRAILING_SLASH, '')}
		</a>
	);
}

export function MachineFacts({ instance }: Readonly<{ instance: Instance }>) {
	const { snapshot } = usePage();
	const { pendingLabel } = useInstanceControls(instance.name);
	const status = statusLineOf(instance, snapshot.read_at, pendingLabel);

	return (
		<dl className="card card-body facts">
			<dt>App</dt>
			<dd>
				<StatusPill kind={status.kind} text={status.text} />
			</dd>
			<dt>Mémoire</dt>
			<dd>{formatMemory(instance.app?.memory_bytes) || 'aucune'}</dd>
			<dt>Services</dt>
			<dd>
				<ServicesValue instance={instance} />
			</dd>
			<dt>Adresse directe</dt>
			<dd>
				<AddressValue instance={instance} />
			</dd>
			<dt>Branche</dt>
			<dd className="mono" data-may-break="branch">
				{instance.branch ?? 'inconnue'}
			</dd>
			<dt>Chemin</dt>
			<dd>
				<span className="mono" data-may-break="path">
					{instance.path}
				</span>{' '}
				<CopyTextButton text={instance.path} subject="le chemin" />
			</dd>
		</dl>
	);
}
