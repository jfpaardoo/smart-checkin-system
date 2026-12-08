import React from 'react';
import { useTranslation } from 'react-i18next';
import { ExternalLink, FileCode2 } from 'lucide-react';

export default function SwaggerDocs() {
  const { t } = useTranslation();

  return (
    <div className="max-w-7xl mx-auto px-4 sm:px-6 pt-4 pb-8">
      <div className="rounded-3xl overflow-hidden border border-white/60 dark:border-white/10 bg-white/50 dark:bg-slate-900/60 backdrop-blur-xl shadow-[0_8px_32px_0_rgba(31,38,135,0.08)]">
        <div className="px-5 py-3.5 border-b border-white/50 dark:border-white/10 flex flex-wrap items-center justify-between gap-3 bg-white/40 dark:bg-slate-800/50">
          <div className="flex items-center gap-2.5 text-slate-800 dark:text-slate-100 font-bold text-sm sm:text-base">
            <FileCode2 size={18} className="text-[#73841e] dark:text-[#d4e84a]" aria-hidden="true" />
            <span>{t('navbar.apiDocs', 'API Docs')}</span>
          </div>
          <a
            href="/swagger-ui/index.html"
            target="_blank"
            rel="noopener noreferrer"
            className="da-btn-secondary px-3.5 py-1.5 rounded-full text-xs font-bold inline-flex items-center gap-1.5 text-decoration-none"
          >
            <ExternalLink size={13} aria-hidden="true" />
            <span>{t('common.openInNewTab', 'Abrir en pestaña nueva')}</span>
          </a>
        </div>
        <iframe
          src="/swagger-ui/index.html"
          title={t('navbar.apiDocs', 'API Docs')}
          className="w-full h-[calc(100dvh-180px)] min-h-[540px] border-0 bg-white"
          sandbox="allow-scripts allow-same-origin allow-forms allow-popups"
        />
      </div>
    </div>
  );
}
