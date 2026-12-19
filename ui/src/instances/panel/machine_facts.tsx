import { Trans, useLingui } from '@lingui/react/macro';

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
	const { t } = useLingui();
	const address = directAddressOf(instance);
	if (address === null) {
		return t({ message: 'none', context: 'feminine' });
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
	const { t } = useLingui();
	const { snapshot } = usePage();
	const { pendingLabel } = useInstanceControls(instance.name);
	const status = statusLineOf(instance, snapshot.read_at, pendingLabel);

	return (
		<dl className="card card-body facts">
			<dt>
				<Trans>App</Trans>
			</dt>
			<dd>
				<StatusPill kind={status.kind} text={status.text} />
			</dd>
			<dt>
				<Trans>Memory</Trans>
			</dt>
			<dd>
				{formatMemory(instance.app?.memory_bytes) ||
					t({ message: 'none', context: 'feminine' })}
			</dd>
			<dt>
				<Trans>Services</Trans>
			</dt>
			<dd>
				<ServicesValue instance={instance} />
			</dd>
			<dt className="facts-wide">
				<Trans>Direct address</Trans>
			</dt>
			<dd className="facts-wide">
				<AddressValue instance={instance} />
			</dd>
			<dt>
				<Trans>Branch</Trans>
			</dt>
			<dd className="mono" data-may-break="branch">
				{instance.branch ?? t({ message: 'unknown', context: 'feminine' })}
			</dd>
			<dt className="facts-wide">
				<Trans>Path</Trans>
			</dt>
			<dd className="facts-wide value-with-control">
				<span className="facts-value mono" data-may-break="path">
					{instance.path}
				</span>
				<CopyTextButton text={instance.path} subject={t`the path`} />
			</dd>
		</dl>
	);
}
