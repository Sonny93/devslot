import { useCallback, useEffect, useRef } from 'react';

/** Says whether the component is still there, to a callback that outlives it. */
export function useIsShown(): () => boolean {
	const isShownRef = useRef(false);
	useEffect(() => {
		isShownRef.current = true;
		return () => {
			isShownRef.current = false;
		};
	}, []);
	return useCallback(() => isShownRef.current, []);
}
