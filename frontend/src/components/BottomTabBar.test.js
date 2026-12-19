import React from 'react';
import { render, screen, fireEvent, act } from '../test-utils';
import BottomTabBar from './BottomTabBar';
import tokenService from '../services/token.service';
import soundAndHaptics from '../util/soundAndHaptics';

const mockNavigate = vi.fn();
vi.mock('react-router-dom', async () => {
    const actual = await vi.importActual('react-router-dom');
    return {
        ...actual,
        useNavigate: () => mockNavigate
    };
});

vi.mock('../services/token.service');
vi.mock('../util/soundAndHaptics', () => {
    const mock = {
        playClick: vi.fn(),
        vibrateLight: vi.fn(),
        vibrateSuccess: vi.fn(),
        vibrateWarning: vi.fn(),
        vibrateError: vi.fn()
    };
    return { default: mock, ...mock };
});

const dispatchPointer = (target, lowerType, init = {}) => {
    const type = `on${lowerType}` in target
        ? lowerType
        : lowerType.replace(/^pointer([a-z])/, (_, ch) => `Pointer${ch.toUpperCase()}`);
    const evt = new globalThis.PointerEvent(type, { bubbles: true, cancelable: true, ...init });
    Object.entries(init).forEach(([k, v]) => {
        if (evt[k] !== v) {
            Object.defineProperty(evt, k, { value: v, configurable: true });
        }
    });
    fireEvent(target, evt);
};

describe('BottomTabBar Component', () => {
    beforeAll(() => {
        if (typeof globalThis.PointerEvent === 'undefined') {
            globalThis.PointerEvent = globalThis.MouseEvent;
        }
    });

    afterEach(() => {
        vi.clearAllMocks();
    });

    test('renders nothing when user is not logged in', () => {
        tokenService.getUser.mockReturnValue(null);
        render(<BottomTabBar />);
        expect(screen.queryByRole('navigation')).not.toBeInTheDocument();
    });

    test('renders standard employee tabs including checkin', () => {
        tokenService.getUser.mockReturnValue({
            username: 'employee1',
            roles: ['EMPLOYEE']
        });

        render(<BottomTabBar />);

        expect(screen.getByRole('navigation', { name: /Navegación inferior móvil|bottom/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Inicio|Home/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Fichar|Check-in/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Mis Cursos|My Courses/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Perfil|Profile/i })).toBeInTheDocument();
    });

    test('renders admin tabs without checkin option', () => {
        tokenService.getUser.mockReturnValue({
            username: 'admin',
            roles: ['ADMIN']
        });

        render(<BottomTabBar />);

        expect(screen.getByRole('link', { name: /Inicio|Home/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Formaciones|Formations/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Generador QR|QR Aula|QR Generator/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Perfil|Profile/i })).toBeInTheDocument();
        expect(screen.queryByRole('link', { name: /Fichar|Check-in/i })).not.toBeInTheDocument();
    });

    test('renders HR manager tabs with analytics', () => {
        tokenService.getUser.mockReturnValue({
            username: 'hr_user',
            roles: ['HR_MANAGER']
        });

        render(<BottomTabBar />);

        expect(screen.getByRole('link', { name: /Inicio|Home/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Formaciones|Formations/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Analíticas|Analytics/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Perfil|Profile/i })).toBeInTheDocument();
    });

    test('calls soundAndHaptics.playClick when a tab is clicked', () => {
        tokenService.getUser.mockReturnValue({
            username: 'employee1',
            roles: ['EMPLOYEE']
        });

        render(<BottomTabBar />);
        const homeLink = screen.getByRole('link', { name: /Inicio|Home/i });
        fireEvent.click(homeLink);

        expect(soundAndHaptics.playClick).toHaveBeenCalled();
    });

    test('updates reactively when auth-change event is dispatched', () => {
        tokenService.getUser.mockReturnValue(null);
        render(<BottomTabBar />);
        expect(screen.queryByRole('navigation')).not.toBeInTheDocument();

        // Simulate login
        tokenService.getUser.mockReturnValue({
            username: 'admin',
            roles: ['ADMIN']
        });

        act(() => {
            window.dispatchEvent(new Event('auth-change'));
        });

        expect(screen.getByRole('navigation', { name: /Navegación inferior móvil|bottom/i })).toBeInTheDocument();
        expect(screen.getByRole('link', { name: /Formaciones|Formations/i })).toBeInTheDocument();
    });

    test('activates Liquid Glass lens and navigates when sliding capsule across tabs', () => {
        tokenService.getUser.mockReturnValue({
            username: 'admin',
            roles: ['ADMIN']
        });

        render(<BottomTabBar />);
        const track = screen.getByTestId('bottom-tab-track');
        track.getBoundingClientRect = () => ({
            left: 0,
            right: 400,
            top: 0,
            bottom: 60,
            width: 400,
            height: 60
        });

        const capsule = screen.getByTestId('bottom-tab-capsule');
        expect(capsule).toHaveClass('da-tab-sliding-capsule');
        expect(capsule).not.toHaveClass('da-tab-lens-active');

        dispatchPointer(track, 'pointerdown', { clientX: 50, button: 0, pointerId: 1 });
        expect(screen.getByTestId('bottom-tab-capsule')).toHaveClass('da-tab-lens-active');

        // Drag into second tab (/formations, x=150 out of 400)
        dispatchPointer(track, 'pointermove', { clientX: 150, pointerId: 1 });
        expect(soundAndHaptics.vibrateLight).toHaveBeenCalled();

        // Release on third tab (/qr-generator, x=250 out of 400)
        dispatchPointer(track, 'pointerup', { clientX: 250, pointerId: 1 });
        expect(soundAndHaptics.playClick).toHaveBeenCalled();
        expect(mockNavigate).toHaveBeenCalledWith('/qr-generator');
        expect(screen.getByTestId('bottom-tab-capsule')).toHaveClass('da-tab-sliding-capsule');
    });

    test('resets lens without navigating on pointerCancel', () => {
        tokenService.getUser.mockReturnValue({
            username: 'admin',
            roles: ['ADMIN']
        });

        render(<BottomTabBar />);
        const track = screen.getByTestId('bottom-tab-track');
        track.getBoundingClientRect = () => ({
            left: 0,
            right: 400,
            top: 0,
            bottom: 60,
            width: 400,
            height: 60
        });

        dispatchPointer(track, 'pointerdown', { clientX: 50, button: 0, pointerId: 1 });
        dispatchPointer(track, 'pointermove', { clientX: 250, pointerId: 1 });
        dispatchPointer(track, 'pointercancel', { pointerId: 1 });

        expect(mockNavigate).not.toHaveBeenCalled();
        expect(screen.getByTestId('bottom-tab-capsule')).toHaveClass('da-tab-sliding-capsule');
    });
});
