import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import '@testing-library/jest-dom';
import FormationAttendeesTable from './FormationAttendeesTable';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key, defaultVal) => (typeof defaultVal === 'string' ? defaultVal : key)
  })
}));

const sampleUsers = [
  { id: 1, firstName: 'Ana', lastName: 'García', username: 'anag', personalCode: '1001', company: { id: 10, name: 'Logística Norte' } },
  { id: 2, firstName: 'Bruno', lastName: 'López', username: 'brunol', personalCode: '1002', company: 'Logística Sur' },
  { id: 3, firstName: 'Clara', lastName: 'Ruiz', username: 'clarar', personalCode: '1003', company: 'Central' },
  { id: 4, firstName: 'David', lastName: 'Sánchez', username: 'davids', personalCode: '1004', company: 'Central' }
];

const publishedFormation = {
  id: 55,
  name: 'Seguridad Vial',
  status: 'PUBLISHED',
  isClosed: false,
  attendances: [
    {
      id: 101,
      user: sampleUsers[1],
      checkInDate: '2026-12-08T09:00:00Z',
      checkOutDate: null,
      withinWorkingHours: true,
      signature: null
    },
    {
      id: 102,
      user: sampleUsers[2],
      checkInDate: '2026-12-08T08:00:00Z',
      checkOutDate: '2026-12-08T10:00:00Z',
      withinWorkingHours: true,
      signature: 'sig_clara.png'
    }
  ]
};

describe('FormationAttendeesTable Eventbrite Roster', () => {
  const handlers = {
    handleAddUser: vi.fn(),
    handleRemoveUser: vi.fn(),
    onViewSignature: vi.fn(),
    onDownloadPdf: vi.fn(),
    onManualCheckin: vi.fn(),
    onQuickManualCheckout: vi.fn(),
    onManualCheckout: vi.fn()
  };

  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders the full roster with live progress counters and direct Check-in / Check-out buttons', () => {
    render(
      <FormationAttendeesTable
        formation={publishedFormation}
        allUsers={sampleUsers}
        {...handlers}
      />
    );

    expect(screen.getAllByText('Ana García').length).toBeGreaterThan(0);
    expect(screen.getByText('@anag • Logística Norte')).toBeInTheDocument();
    expect(screen.queryByText(/\[object Object\]/)).not.toBeInTheDocument();
    expect(screen.getAllByText('Bruno López').length).toBeGreaterThan(0);
    expect(screen.getAllByText('Clara Ruiz').length).toBeGreaterThan(0);
    expect(screen.getAllByText('David Sánchez').length).toBeGreaterThan(0);

    // One-click Check-in for unregistered users (Ana & David)
    fireEvent.click(screen.getAllByRole('button', { name: 'Check-in Ana García' })[0]);
    expect(handlers.onManualCheckin).toHaveBeenCalledWith(1, true);

    // One-click Check-out for in-progress user (Bruno)
    fireEvent.click(screen.getAllByRole('button', { name: 'Check-out Bruno López' })[0]);
    expect(handlers.onQuickManualCheckout).toHaveBeenCalledWith(2);

    // Signature modal trigger for in-progress user (Bruno)
    fireEvent.click(screen.getAllByRole('button', { name: 'Salida con firma' })[0]);
    expect(handlers.onManualCheckout).toHaveBeenCalledWith(publishedFormation.attendances[0]);
  });

  it('respects outside-working-hours toggle when triggering manual Check-in', () => {
    render(
      <FormationAttendeesTable
        formation={publishedFormation}
        allUsers={sampleUsers}
        {...handlers}
      />
    );

    fireEvent.click(screen.getByRole('button', { name: 'Fuera horario' }));
    fireEvent.click(screen.getAllByRole('button', { name: 'Check-in David Sánchez' })[0]);
    expect(handlers.onManualCheckin).toHaveBeenCalledWith(4, false);
  });

  it('filters roster by status pill and shows preassign button for DRAFT formations', () => {
    const draftFormation = { ...publishedFormation, status: 'DRAFT', attendances: [] };
    render(
      <FormationAttendeesTable
        formation={draftFormation}
        allUsers={sampleUsers}
        {...handlers}
      />
    );

    const preassignButtons = screen.getAllByRole('button', { name: /Preasignar/i });
    expect(preassignButtons.length).toBeGreaterThan(0);
    fireEvent.click(preassignButtons[0]);
    expect(handlers.handleAddUser).toHaveBeenCalledWith(1);
  });

  it('filters by quick pill', () => {
    render(
      <FormationAttendeesTable
        formation={publishedFormation}
        allUsers={sampleUsers}
        {...handlers}
      />
    );

    fireEvent.click(screen.getByRole('button', { name: /En curso/i }));
    expect(screen.getAllByText('Bruno López').length).toBeGreaterThan(0);
    expect(screen.queryByText('Ana García')).not.toBeInTheDocument();
  });
});
