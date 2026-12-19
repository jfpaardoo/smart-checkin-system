import { useEffect, useLayoutEffect, useRef } from 'react';

export const usePresenterShortcuts = ({ onToggleFullscreen, onRefreshToken, isFullscreen, onExitFullscreen }) => {
    const stateRef = useRef({ onToggleFullscreen, onRefreshToken, isFullscreen, onExitFullscreen });

    useLayoutEffect(() => {
        stateRef.current = { onToggleFullscreen, onRefreshToken, isFullscreen, onExitFullscreen };
    }, [onToggleFullscreen, onRefreshToken, isFullscreen, onExitFullscreen]);

    useEffect(() => {
        const handleKeyDown = (e) => {
            if (['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target?.tagName)) return;

            const current = stateRef.current;
            if (e.key === 'f' || e.key === 'F') {
                e.preventDefault();
                current.onToggleFullscreen();
            } else if (e.key === ' ' || e.code === 'Space') {
                e.preventDefault();
                current.onRefreshToken(true);
            } else if (e.key === 'Escape' && current.isFullscreen) {
                current.onExitFullscreen();
            }
        };
        window.addEventListener('keydown', handleKeyDown);
        return () => window.removeEventListener('keydown', handleKeyDown);
    }, []);
};
