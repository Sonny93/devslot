import { useCallback, useEffect, useState } from 'react';

import { fetchState } from '#api.ts';
import { readMachineName } from '#read_machine_name.ts';

type UseMachineNameReturn = {
	machineName: string | null;
	isReading: boolean;
	readAgain: () => void;
};

export function useMachineName(): UseMachineNameReturn {
	const [machineName, setMachineName] = useState<string | null>(null);
	const [isReading, setIsReading] = useState(true);
	const [readCount, setReadCount] = useState(0);

	useEffect(() => {
		const controller = new AbortController();
		const showMachineName = (name: string | null) => {
			if (controller.signal.aborted) return;
			setMachineName(name);
			setIsReading(false);
		};

		fetchState(controller.signal)
			.then((answer) => showMachineName(readMachineName(answer)))
			.catch(() => showMachineName(null));

		return () => controller.abort();
	}, [readCount]);

	const readAgain = useCallback(() => {
		setIsReading(true);
		setReadCount((count) => count + 1);
	}, []);

	return { machineName, isReading, readAgain };
}
