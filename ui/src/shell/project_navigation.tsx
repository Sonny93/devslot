import { useLingui } from '@lingui/react/macro';
import { Drawer } from '@minimalstuff/ui';

import { Sidebar, type SidebarProps } from '#shell/sidebar.tsx';

type NavigationProps = {
	sidebar: SidebarProps;
	/** The sidebar is a drawer on narrow screens. */
	isNarrow: boolean;
	isDrawerOpen: boolean;
	onClose: () => void;
};

export function ProjectNavigation({
	sidebar,
	isNarrow,
	isDrawerOpen,
	onClose,
}: Readonly<NavigationProps>) {
	const { t } = useLingui();
	if (!isNarrow) {
		return <Sidebar {...sidebar} />;
	}
	return (
		<Drawer
			isOpen={isDrawerOpen}
			side="left"
			size="sm"
			title={t`Projects`}
			onClose={onClose}
		>
			<div className="drawer-projects">
				<Sidebar {...sidebar} headingClassName="visually-hidden" />
			</div>
		</Drawer>
	);
}
