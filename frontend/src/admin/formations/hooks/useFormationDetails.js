import { useState, useCallback, useRef, useEffect } from 'react';
import dayjs from 'dayjs';
import api from '../../../services/api';
import useFetchState from '../../../util/useFetchState';
import tokenService from '../../../services/token.service';
import { useSubscription } from '../../../hooks/useSubscription';
import { useTranslation } from 'react-i18next';
import { useToast } from '../../../components/ToastProvider';
import { saveBlobFile } from '../../../util/downloadExportFile';

export function useFormationDetails(id) {
  const { t } = useTranslation();
  const toast = useToast();
  const jwt = tokenService.getUser();

  const [formation, setFormation] = useFetchState(
    null,
    `/api/v1/formations/${id}`,
    jwt,
    null,
    null,
    id
  );

  const [allUsers] = useFetchState(
    [],
    `/api/v1/users`,
    jwt,
    null,
    null
  );

  const [isAddingUser, setIsAddingUser] = useState(false);
  const [busyUserIds, setBusyUserIds] = useState({});

  const setUserBusy = useCallback((userId, action) => {
    setBusyUserIds((prev) => ({ ...prev, [userId]: action }));
  }, []);

  const clearUserBusy = useCallback((userId) => {
    setBusyUserIds((prev) => {
      const next = { ...prev };
      delete next[userId];
      return next;
    });
  }, []);

  const reloadTimerRef = useRef(null);

  const reloadFormation = useCallback(() => {
    api.get(`/formations/${id}`)
      .then((response) => setFormation(response.data))
      .catch((e) => console.error("Error refreshing formation", e));
  }, [id, setFormation]);

  const scheduleReload = useCallback(() => {
    if (reloadTimerRef.current) {
      clearTimeout(reloadTimerRef.current);
    }
    reloadTimerRef.current = setTimeout(() => {
      reloadTimerRef.current = null;
      reloadFormation();
    }, 300);
  }, [reloadFormation]);

  useEffect(() => {
    return () => {
      if (reloadTimerRef.current) {
        clearTimeout(reloadTimerRef.current);
      }
    };
  }, []);

  useSubscription(`/topic/formations/${id}`, scheduleReload);
  useSubscription('/topic/formations', scheduleReload);

  const handleAddUser = async (userId) => {
    if (!userId || isAddingUser) return;
    setIsAddingUser(true);
    try {
      await api.post(`/formations/${id}/attendances`, { userId: Number(userId) });
      toast.success(t('formationDetails.userAdded', 'Usuario añadido correctamente.'));
      reloadFormation();
      return true;
    } catch (err) {
      const msg = err.response?.data?.message || t('formationDetails.userAddError', 'Error al añadir usuario.');
      toast.error(msg);
      return false;
    } finally {
      setIsAddingUser(false);
    }
  };

  const handleRemoveUser = (userId) => {
    toast.confirm(t('formationDetails.userRemoveConfirm', '¿Seguro que deseas eliminar este usuario de la formación?'), async () => {
      try {
        await api.delete(`/formations/${id}/attendances/${userId}`);
        toast.success(t('formationDetails.userRemoved', 'Usuario eliminado correctamente.'));
        reloadFormation();
      } catch (err) {
        const msg = err.response?.data?.message || t('formationDetails.userRemoveError', 'Error al eliminar usuario.');
        toast.error(msg);
      }
    });
  };

  const handleDeleteFormation = () => {
    toast.confirm(t('formations.deleteConfirm', '¿Seguro que deseas eliminar esta formación?'), async () => {
      try {
        await api.delete(`/formations/${id}`);
        toast.success(t('formations.deleted', 'Formación eliminada correctamente'));
        window.location.href = "/formations";
      } catch (err) {
        const msg = err.response?.data?.message || t('formations.deleteError', 'Error al eliminar la formación');
        toast.error(msg);
      }
    });
  };

  const [isDownloadingSheet, setIsDownloadingSheet] = useState(null);

  const downloadSignaturePdf = async (attendanceId) => {
    try {
      const res = await api.get(`/certificates/attendance/${attendanceId}`, { responseType: 'blob' });
      await saveBlobFile(res.data, `certificate_${attendanceId}.pdf`, 'application/pdf');
    } catch (err) {
      console.error("Error downloading PDF:", err);
      toast.error(t('formationDetails.downloadPdfError', 'Error al descargar el PDF.'));
    }
  };

  const downloadOfficialSheet = async (format = 'excel') => {
    if (isDownloadingSheet) return;
    const targetFormat = format === 'pdf' ? 'pdf' : 'excel';
    setIsDownloadingSheet(targetFormat);
    try {
      const yearMonth = formation?.formationDate 
        ? dayjs(formation.formationDate).format('YYYYMM') 
        : dayjs().format('YYYYMM');
      
      const formationWord = t('formations.titleUppercase', 'FORMACIÓN').toUpperCase();
      const summaryWord = t('formationDetails.summaryAndAttendanceRecord', 'SUMARIO Y REGISTRO DE PRESENCIAS').toUpperCase();
      const safeName = (formation?.name || 'FORMACION').toUpperCase().replace(/[\\/:*?"<>|~#%&{}]/g, '_').trim();
      
      const isPdf = targetFormat === 'pdf';
      const extension = isPdf ? 'pdf' : 'xlsx';
      const mimeType = isPdf
        ? 'application/pdf'
        : 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
      const filename = `${yearMonth}_${formationWord}_${safeName}_${summaryWord}_FOR_99 HRS.${extension}`;

      const res = await api.get(`/exports/formations/${id}/official-sheet`, {
        params: {
          formationWord,
          summaryWord,
          filename,
          format: targetFormat
        },
        responseType: 'blob'
      });
      
      await saveBlobFile(res.data, filename, mimeType);
      toast.success(t('formationDetails.officialSheetDownloaded', 'Registro oficial FOR 99 descargado y sincronizado con éxito.'));
    } catch (err) {
      console.error("Error downloading official sheet:", err);
      let errorMsg = t('formationDetails.downloadOfficialSheetError', 'Error al descargar el registro oficial FOR 99.');
      if (err.response?.data instanceof Blob) {
        try {
          const text = await err.response.data.text();
          const json = JSON.parse(text);
          if (json.message) errorMsg = json.message;
        } catch (parseError) {
          console.debug("Could not parse error response blob as JSON:", parseError);
        }
      }
      toast.error(errorMsg);
    } finally {
      setIsDownloadingSheet(false);
    }
  };

  const handleCloseFormation = async ({ signature, observations, trainerName, location }) => {
    try {
      const res = await api.post(`/formations/${id}/close`, {
        signature,
        observations,
        trainerName,
        location
      });
      setFormation(res.data);
      toast.success(t('formationDetails.closeSuccess', 'Formación finalizada y certificada con éxito.'));
      return true;
    } catch (err) {
      console.error("Error closing formation:", err);
      const msg = err.response?.data?.message || t('formationDetails.closeError', 'Error al finalizar la formación.');
      toast.error(msg);
      return false;
    }
  };

  const handleManualCheckin = useCallback(async (userId, withinWorkingHours = true) => {
    if (!userId) return false;
    setUserBusy(userId, 'checkin');
    try {
      const res = await api.post(`/formations/${id}/attendances/${userId}/checkin`, {
        withinWorkingHours
      });
      setFormation(res.data);
      if (typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
        navigator.vibrate(15);
      }
      toast.success(t('formationDetails.manualCheckinSuccess', 'Entrada registrada manualmente con éxito.'));
      return true;
    } catch (err) {
      console.error("Error in manual checkin:", err);
      const msg = err.response?.data?.message || t('formationDetails.manualCheckinError', 'Error al registrar la entrada manual.');
      toast.error(msg);
      return false;
    } finally {
      clearUserBusy(userId);
    }
  }, [id, setFormation, setUserBusy, clearUserBusy, toast, t]);

  const handleManualCheckout = useCallback(async (userId, signature) => {
    try {
      const res = await api.post(`/formations/${id}/attendances/${userId}/checkout`, {
        signature: signature || null
      });
      setFormation(res.data);
      if (typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
        navigator.vibrate(15);
      }
      toast.success(t('formationDetails.manualCheckoutSuccess', 'Salida registrada manualmente con éxito.'));
      return true;
    } catch (err) {
      console.error("Error in manual checkout:", err);
      const msg = err.response?.data?.message || t('formationDetails.manualCheckoutError', 'Error al registrar la salida manual.');
      toast.error(msg);
      return false;
    }
  }, [id, setFormation, toast, t]);

  const handleQuickManualCheckout = useCallback(async (userId) => {
    if (!userId) return false;
    setUserBusy(userId, 'checkout');
    try {
      return await handleManualCheckout(userId, null);
    } finally {
      clearUserBusy(userId);
    }
  }, [handleManualCheckout, setUserBusy, clearUserBusy]);

  const downloadCalendarIcs = async () => {
    try {
      const res = await api.get(`/formations/${id}/calendar.ics`, { responseType: 'blob' });
      const safeName = (formation?.name || 'formation').replace(/[\\/:*?"<>|~#%&{}]/g, '_') + '.ics';
      await saveBlobFile(res.data, safeName, 'text/calendar');
      toast.success(t('formationDetails.calendarDownloaded', 'Convocatoria descargada (.ics) para tu calendario.'));
    } catch (err) {
      console.error("Error downloading .ics calendar:", err);
      toast.error(t('formationDetails.calendarError', 'Error al descargar la convocatoria de calendario.'));
    }
  };

  const hasAttendees = (formation?.attendances?.length || 0) > 0;
  const allAttendeesCompleted = !hasAttendees || formation.attendances.every(
    (a) => a.checkOutDate && a.signature
  );
  const canCloseFormation = !formation?.isClosed && allAttendeesCompleted;

  return {
    formation,
    allUsers,
    isAddingUser,
    busyUserIds,
    reloadFormation,
    handleAddUser,
    handleRemoveUser,
    handleDeleteFormation,
    downloadSignaturePdf,
    downloadOfficialSheet,
    downloadCalendarIcs,
    isDownloadingSheet,
    handleCloseFormation,
    handleManualCheckin,
    handleQuickManualCheckout,
    handleManualCheckout,
    allAttendeesCompleted,
    canCloseFormation
  };
}
