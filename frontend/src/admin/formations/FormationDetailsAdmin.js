import React, { useState } from "react";
import { ArrowLeft, CheckCheck, ChevronDown, ChevronUp, Download, FileSpreadsheet, FileText, Loader2, Lock, Pencil, QrCode, Rocket, Share2, Trash2 } from 'lucide-react';
import DynamicIcon from '../../components/DynamicIcon';
import { Link } from "react-router-dom";
import { useTranslation } from "react-i18next";
import dayjs from "dayjs";
import getIdFromUrl from "../../util/getIdFromUrl";
import { CardGhostLoader } from "../../components/GhostLoader";
import { getCleanFileInfo } from "../../util/fileUtils";
import api from "../../services/api";
import { saveBlobFile, shareBlobFile } from "../../util/downloadExportFile";
import SecureImage from "../../components/SecureImage";
import { useToast } from "../../components/ToastProvider";
import GlassButton from "../../components/GlassButton";
import StatusBadge from "../../components/StatusBadge";

import { useFormationDetails } from "./hooks/useFormationDetails";
import FormationAttendeesTable from "./components/FormationAttendeesTable";
import { DocumentPreviewModal, AttendanceDetailsModal, CloseFormationModal, AdminCheckoutModal } from "./components/FormationModals";
import PublishFormationModal from "./components/PublishFormationModal";
import CalendarSyncDropdown from "../../components/CalendarSyncDropdown";

import FormationDetailsHeader from "./components/FormationDetailsHeader";
import FormationInfoCard from "./components/FormationInfoCard";

export default function FormationDetailsAdmin() {
  const id = getIdFromUrl(2);
  const { t } = useTranslation();
  const toast = useToast();

  const {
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
    isDownloadingSheet,
    handleCloseFormation,
    handleManualCheckin,
    handleQuickManualCheckout,
    handleManualCheckout,
    canCloseFormation
  } = useFormationDetails(id);

  const [selectedAttendance, setSelectedAttendance] = useState(null);
  const [modalOpen, setModalOpen] = useState(false);
  const [closeModalOpen, setCloseModalOpen] = useState(false);
  const [publishModalOpen, setPublishModalOpen] = useState(false);
  const [checkoutTarget, setCheckoutTarget] = useState(null);

  const [documentModalOpen, setDocumentModalOpen] = useState(false);
  const [selectedDocument, setSelectedDocument] = useState({ url: "", name: "", itemId: null, type: "unknown" });
  const [docsOpen, setDocsOpen] = useState(false);
  const [docActionKey, setDocActionKey] = useState(null);

  const handleQuickDocAction = async (e, fileMeta, mode) => {
    e.stopPropagation();
    if (!formation?.id || !fileMeta?.itemId || docActionKey) return;
    const key = `${mode}:${fileMeta.itemId}`;
    setDocActionKey(key);
    try {
      const res = await api.get(`/formations/${formation.id}/documents/download`, {
        params: { itemId: fileMeta.itemId },
        responseType: 'blob'
      });
      const mimeType = res.data?.type || 'application/octet-stream';
      if (mode === 'share') {
        await shareBlobFile(res.data, fileMeta.name, mimeType, { toast, t });
      } else {
        const saved = await saveBlobFile(res.data, fileMeta.name, mimeType);
        if (saved) {
          toast.success(t('common.downloadSuccess', 'Documento descargado con éxito'));
        }
      }
    } catch (err) {
      console.error(`Error ${mode}ing formation document:`, err);
      toast.error(
        mode === 'share'
          ? t('common.shareError', 'Error al compartir el documento')
          : t('common.downloadError', 'Error al descargar el documento')
      );
    } finally {
      setDocActionKey(null);
    }
  };

  const renderStatusBadge = () => {
    if (formation.status === 'DRAFT') {
      return <StatusBadge variant="warning">{t('formation.statusDraft', 'Borrador')}</StatusBadge>;
    }
    if (formation.isClosed || formation.status === 'CLOSED') {
      return <StatusBadge variant="neutral">{t('formationDetails.statusClosed', 'Cerrada y Firmada')}</StatusBadge>;
    }
    return <StatusBadge variant="success" pulse>{t('formationDetails.statusPublished', 'Publicada / Abierta')}</StatusBadge>;
  };

  const openDocumentModal = (e, fileMeta) => {
    e.currentTarget.blur();
    setSelectedDocument({ url: fileMeta.url, name: fileMeta.name, itemId: fileMeta.itemId || null, type: fileMeta.type });
    setDocumentModalOpen(true);
  };

  if (!formation) return <CardGhostLoader />;

  return (
    <div className="da-container">
      <div className="da-card">
        <FormationDetailsHeader
          id={id}
          formation={formation}
          isDownloadingSheet={isDownloadingSheet}
          downloadOfficialSheet={downloadOfficialSheet}
          canCloseFormation={canCloseFormation}
          setPublishModalOpen={setPublishModalOpen}
          setCloseModalOpen={setCloseModalOpen}
          handleDeleteFormation={handleDeleteFormation}
          toast={toast}
          t={t}
        />

        {/* Banner destacado si está en Borrador */}
        {formation.status === 'DRAFT' && (
          <div className="p-4 rounded-2xl bg-amber-500/15 border border-amber-500/30 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-3 mb-6 da-fade-in shadow-xs">
            <div className="flex items-center gap-3">
              <div className="w-10 h-10 rounded-2xl bg-amber-500/20 text-amber-700 dark:text-amber-300 flex items-center justify-center shrink-0">
                <Rocket  size={18}  aria-hidden="true"/>
              </div>
              <div>
                <h4 className="text-sm font-bold text-slate-900 dark:text-slate-100 m-0">
                  {t('formation.draftBannerTitle', 'Formación en Borrador')}
                </h4>
                <p className="text-xs text-slate-600 dark:text-slate-400 m-0 mt-0.5">
                  {t('formation.draftBannerDesc', 'Esta formación no está visible para los empleados ni permite registrar asistencia hasta que sea publicada.')}
                </p>
              </div>
            </div>
            <GlassButton
              type="button"
              variant="primary"
              onClick={() => setPublishModalOpen(true)}
              icon={<Rocket size="1em"   aria-hidden="true"/>}
              className="px-5 py-2.5 text-xs font-bold rounded-2xl shadow-md shrink-0 w-full sm:w-auto justify-center"
            >
              <span>{t('formation.publishTitle', 'Publicar Ahora')}</span>
            </GlassButton>
          </div>
        )}

        <FormationInfoCard
          formation={formation}
          renderStatusBadge={renderStatusBadge}
          docsOpen={docsOpen}
          setDocsOpen={setDocsOpen}
          docActionKey={docActionKey}
          openDocumentModal={openDocumentModal}
          handleQuickDocAction={handleQuickDocAction}
          t={t}
        />

        <FormationAttendeesTable
          formation={formation}
          allUsers={allUsers}
          isAddingUser={isAddingUser}
          busyUserIds={busyUserIds}
          handleAddUser={handleAddUser}
          handleRemoveUser={handleRemoveUser}
          onViewSignature={(att) => {
            setSelectedAttendance(att);
            setModalOpen(true);
          }}
          onDownloadPdf={downloadSignaturePdf}
          onManualCheckin={handleManualCheckin}
          onQuickManualCheckout={handleQuickManualCheckout}
          onManualCheckout={(att) => setCheckoutTarget(att)}
        />
      </div>

      <DocumentPreviewModal
        isOpen={documentModalOpen}
        toggle={() => setDocumentModalOpen(false)}
        document={selectedDocument}
        formationId={formation?.id}
      />

      <AdminCheckoutModal
        isOpen={!!checkoutTarget}
        toggle={() => setCheckoutTarget(null)}
        attendance={checkoutTarget}
        onConfirmCheckout={handleManualCheckout}
      />

      <AttendanceDetailsModal
        isOpen={modalOpen}
        toggle={() => setModalOpen(false)}
        attendance={selectedAttendance}
        formationName={formation?.name}
      />

      <CloseFormationModal
        isOpen={closeModalOpen}
        toggle={() => setCloseModalOpen(false)}
        formation={formation}
        onCloseFormation={handleCloseFormation}
      />

      <PublishFormationModal
        isOpen={publishModalOpen}
        onClose={() => setPublishModalOpen(false)}
        formation={formation}
        onPublishSuccess={() => {
          setPublishModalOpen(false);
          reloadFormation();
        }}
      />
    </div>
  );
}