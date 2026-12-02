import api from '../services/api';

// Set tracking all currently ongoing downloads to prevent duplicate clicks
const activeExports = new Set();

function triggerAnchorDownload(blob, filename) {
  if (typeof window === 'undefined' || !window.URL) {
    return false;
  }

  const downloadUrl = window.URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.style.display = 'none';
  a.href = downloadUrl;
  a.download = filename;
  document.body.appendChild(a);
  a.click();

  setTimeout(() => {
    try {
      a.remove();
      window.URL.revokeObjectURL(downloadUrl);
    } catch {
      // Ignore cleanup errors
    }
  }, 30000);

  return true;
}

/**
 * Checks whether the current browser exposes the Web Share API.
 * @returns {boolean}
 */
export function canShareFiles() {
  return Boolean(typeof navigator !== 'undefined' && typeof navigator.share === 'function');
}

/**
 * Direct blob downloader compatible with Desktop, Android, iOS Safari, and iOS PWA standalone mode.
 * Always triggers a direct download without hijacking to the native Share Sheet.
 *
 * @param {Blob|ArrayBuffer|any} blobData - Binary data
 * @param {string} filename - Desired filename
 * @param {string} [mimeType='application/octet-stream'] - Mime type
 * @returns {Promise<boolean>}
 */
export async function saveBlobFile(blobData, filename, mimeType = 'application/octet-stream') {
  if (!blobData) {
    return false;
  }

  try {
    const blob = blobData instanceof Blob ? blobData : new Blob([blobData], { type: mimeType });
    return triggerAnchorDownload(blob, filename);
  } catch (error) {
    console.error('Failed to save blob file:', error);
    return false;
  }
}

async function attemptNativeFileShare(blob, filename, mimeType, title, text) {
  if (typeof navigator === 'undefined' || typeof navigator.share !== 'function') {
    return null;
  }
  try {
    const file = new File([blob], filename, { type: blob.type || mimeType });
    const canShare = typeof navigator.canShare !== 'function' || navigator.canShare({ files: [file] });
    if (!canShare) {
      return null;
    }
    await navigator.share({
      files: [file],
      title: title || filename,
      ...(text ? { text } : {})
    });
    return { shared: true, cancelled: false, fallbackDownloaded: false };
  } catch (shareErr) {
    if (shareErr?.name === 'AbortError') {
      return { shared: false, cancelled: true, fallbackDownloaded: false };
    }
    console.debug('Web Share failed, falling back to direct download:', shareErr);
    return null;
  }
}

/**
 * Explicitly shares a file via the Web Share API (`navigator.share`) when supported,
 * falling back to direct download with an informational toast if file sharing is unavailable.
 *
 * @param {Blob|ArrayBuffer|any} blobData - Binary data
 * @param {string} filename - Desired filename
 * @param {string} [mimeType='application/octet-stream'] - Mime type
 * @param {object} [options] - Optional { title, text, toast, t }
 * @returns {Promise<{ shared: boolean, cancelled: boolean, fallbackDownloaded: boolean }>}
 */
export async function shareBlobFile(blobData, filename, mimeType = 'application/octet-stream', options = {}) {
  if (!blobData) {
    return { shared: false, cancelled: false, fallbackDownloaded: false };
  }

  const { title, text, toast, t } = options;
  const blob = blobData instanceof Blob ? blobData : new Blob([blobData], { type: mimeType });

  const nativeResult = await attemptNativeFileShare(blob, filename, mimeType, title, text);
  if (nativeResult) {
    return nativeResult;
  }

  const downloaded = triggerAnchorDownload(blob, filename);
  if (downloaded && toast && t) {
    toast.info(
      t(
        'common.shareNotSupportedFallback',
        'Tu navegador no permite compartir archivos directamente. Se ha descargado el archivo.'
      )
    );
  }
  return { shared: false, cancelled: false, fallbackDownloaded: downloaded };
}

const notifyDownloadSuccess = (toast, t) => {
  if (toast && t) {
    toast.success(t('common.exportSuccess', 'Informe descargado con éxito'));
  }
};

const notifyDownloadError = (toast, t, error) => {
  if (!toast || !t) return;
  if (error.response && error.response.status !== 401) {
    toast.error(t('common.exportError', 'Error al generar la descarga del informe'));
  } else if (!error.response) {
    toast.error(t('common.networkError', 'Error de red o conexión al servidor'));
  }
};

async function handleDirectBlob(blobData, defaultFilename, toast, t) {
  const success = await saveBlobFile(blobData, defaultFilename);
  if (success) {
    notifyDownloadSuccess(toast, t);
  }
  return success;
}

/**
 * Utility function to handle secure binary/file downloads (CSV, Excel, PDF)
 * with automated JWT injection, error handling, and localized Toast notifications.
 * Guards against double-clicks and concurrent download attempts.
 *
 * @param {string} endpoint - API relative path e.g. '/api/v1/exports/formations/csv'
 * @param {string} defaultFilename - Default download filename
 * @param {object} toast - Toast notification provider instance
 * @param {function} t - Translation function
 * @returns {Promise<boolean>} True if download succeeded, false otherwise
 */
export async function downloadExportFile(endpoint, defaultFilename, toast, t) {
  if (!endpoint) return false;

  // Fallback si por error se pasó directamente el Blob de datos en vez del endpoint URL
  if (endpoint instanceof Blob || typeof endpoint !== 'string') {
    return handleDirectBlob(endpoint, defaultFilename, toast, t);
  }

  const cleanEndpoint = endpoint.replace(/^\/api\/v1\/exports\//, '').replace(/^\/exports\//, '');

  if (activeExports.has(cleanEndpoint)) {
    return false; // Prevent duplicate triggers if already downloading
  }

  activeExports.add(cleanEndpoint);

  try {
    const url = `/exports/${cleanEndpoint}`;
    const response = await api.get(url, { responseType: 'blob' });

    if (response.status === 200) {
      const mimeType = response.headers['content-type'] || 'application/octet-stream';
      await saveBlobFile(response.data, defaultFilename, mimeType);
      notifyDownloadSuccess(toast, t);
      return true;
    }
    return false;
  } catch (error) {
    console.error('Failed to download export file:', error);
    notifyDownloadError(toast, t, error);
    return false;
  } finally {
    activeExports.delete(cleanEndpoint);
  }
}

export default downloadExportFile;
