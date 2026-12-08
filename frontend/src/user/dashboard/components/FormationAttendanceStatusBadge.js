import React from 'react';
import StatusBadge from '../../../components/StatusBadge';

export function getAttendanceFlags(att, formation) {
  const isClosed = Boolean(formation?.isClosed || formation?.status === 'CLOSED');
  const isCompleted = Boolean(att?.checkOutDate);
  const isInProgress = Boolean(att?.checkInDate && !att?.checkOutDate);
  const isClosedNonAttended = !att?.checkInDate && !att?.checkOutDate && isClosed;
  const isScheduled = !att?.checkInDate && !att?.checkOutDate && !isClosed;
  return { isCompleted, isInProgress, isClosedNonAttended, isScheduled };
}

export default function FormationAttendanceStatusBadge({ att, formation, t }) {
  const { isCompleted, isInProgress, isScheduled } = getAttendanceFlags(att, formation);

  if (isCompleted) {
    return <StatusBadge variant="success">{t('dashboard.statusCompleted', 'Completada')}</StatusBadge>;
  }
  if (isInProgress) {
    return <StatusBadge variant="warning" pulse>{t('dashboard.statusInProgress', 'En curso')}</StatusBadge>;
  }
  if (isScheduled) {
    return <StatusBadge variant="info">{t('dashboard.statusScheduled', 'Programada')}</StatusBadge>;
  }
  return <StatusBadge variant="neutral">{t('dashboard.statusClosedNonAttended', 'Finalizada')}</StatusBadge>;
}
