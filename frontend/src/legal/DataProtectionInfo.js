import React, { useEffect } from "react";
import { ArrowLeft, Ban, Camera, CloudUpload, Cookie, Database, Lock, Scale, ShieldCheck, UserX } from 'lucide-react';
import { useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";

const PRIVACY_SECTIONS = [
  {
    id: 'sec1',
    icon: Database,
    titleKey: 'privacy.sec1Title',
    titleDefault: '1. Datos que recopilamos y tratamos',
    textKey: 'privacy.sec1Text',
    textDefault: 'El sistema Smart Check-in recopila y procesa exclusivamente los datos necesarios para la gestión formativa, el control horario y la integridad operativa de la plataforma:',
    items: [
      {
        titleKey: 'privacy.sec1Item1Title',
        titleDefault: 'Datos Identificativos:',
        descKey: 'privacy.sec1Item1Desc',
        descDefault: 'Nombre, apellidos, nombre de usuario, correo electrónico corporativo, código personal (PIN de 4 dígitos), empresa asignada y localizador/sede (código de centro de trabajo).',
      },
      {
        titleKey: 'privacy.sec1Item2Title',
        titleDefault: 'Firma Digital y Evidencia:',
        descKey: 'privacy.sec1Item2Desc',
        descDefault: 'Trazo de firma manuscrita digitalizada (almacenada en formato Base64) obligatoria para certificar la asistencia y finalización de cada jornada formativa.',
      },
      {
        titleKey: 'privacy.sec1Item3Title',
        titleDefault: 'Historial Formativo y Métricas:',
        descKey: 'privacy.sec1Item3Desc',
        descDefault: 'Registro de convocatorias asignadas, asistencias, tiempos de permanencia, tasas de asistencia porcentuales y certificados emitidos.',
      },
      {
        titleKey: 'privacy.sec1Item4Title',
        titleDefault: 'Datos de Seguridad y Registro:',
        descKey: 'privacy.sec1Item4Desc',
        descDefault: 'Trazabilidad inmutable de inicios de sesión, intentos fallidos, activación de doble factor (2FA) y dirección IP de origen.',
      },
    ],
  },
  {
    id: 'secNotCollected',
    icon: Ban,
    titleKey: 'privacy.secNotCollectedTitle',
    titleDefault: '2. Datos que NO recopilamos y Garantías de No Intrusión',
    textKey: 'privacy.secNotCollectedText',
    textDefault: 'Para salvaguardar la intimidad de los empleados, el sistema garantiza expresamente que:',
    items: [
      {
        titleKey: 'privacy.secNotCollectedItem1Title',
        titleDefault: 'Geolocalización Puntual para Control de Presencia en Aula:',
        descKey: 'privacy.secNotCollectedItem1Desc',
        descDefault: 'No se realiza ningún rastreo en segundo plano ni continuo. La ubicación GPS se consulta de manera puntual y voluntaria exclusivamente en el momento exacto de registrar el fichaje para verificar la presencia física en el centro o aula autorizada (geofencing) y no se almacena como historial de seguimiento.',
      },
      {
        titleKey: 'privacy.secNotCollectedItem2Title',
        titleDefault: 'Sin Almacenamiento de Fotos ni Vídeos:',
        descKey: 'privacy.secNotCollectedItem2Desc',
        descDefault: 'La cámara sólo decodifica el código QR en memoria RAM local del navegador. Nunca se graban, transfieren ni conservan capturas de imagen o vídeo.',
      },
      {
        titleKey: 'privacy.secNotCollectedItem3Title',
        titleDefault: 'Sin Acceso a Sensores Privados:',
        descKey: 'privacy.secNotCollectedItem3Desc',
        descDefault: 'La plataforma no accede a micrófonos, contactos, registros telefónicos ni archivos personales del dispositivo.',
      },
      {
        titleKey: 'privacy.secNotCollectedItem4Title',
        titleDefault: 'Garantía Cero Biometría en Servidor (Passkeys / WebAuthn):',
        descKey: 'privacy.secNotCollectedItem4Desc',
        descDefault: 'El sistema soporta inicio de sesión con Llaves de Acceso (Passkeys FIDO2). La verificación biométrica (huella dactilar, Face ID o Windows Hello) se ejecuta exclusivamente en el chip de seguridad local de su propio dispositivo (Secure Enclave / TPM). El servidor NUNCA recibe, procesa ni almacena datos biométricos (conforme al Art. 9 del RGPD), custodiando únicamente la clave pública criptográfica.',
      },
      {
        titleKey: 'privacy.secNotCollectedItem5Title',
        titleDefault: 'Sin Rastreo Comercial ni Cesión a Terceros:',
        descKey: 'privacy.secNotCollectedItem5Desc',
        descDefault: 'No se monitoriza la actividad del usuario fuera de la aplicación ni se comercializan datos con anunciantes o redes publicitarias.',
      },
    ],
  },
  {
    id: 'secCookies',
    icon: Cookie,
    titleKey: 'privacy.secCookiesTitle',
    titleDefault: '3. Cookies y Almacenamiento Técnico Estrictamente Necesario',
    textKey: 'privacy.secCookiesText',
    textDefault: 'La plataforma NO emplea cookies de marketing, publicidad comportamental ni analítica de terceros. Únicamente se utiliza almacenamiento técnico local (Local Storage y Cookies de sesión) estrictamente imprescindible:',
    items: [
      {
        titleKey: 'privacy.secCookiesItem1Title',
        titleDefault: 'Token de Sesión Criptográfico (jwt):',
        descKey: 'privacy.secCookiesItem1Desc',
        descDefault: 'Almacena de forma segura el token JWT para mantener activa la sesión autenticada del usuario mientras navega.',
      },
      {
        titleKey: 'privacy.secCookiesItem2Title',
        titleDefault: 'Preferencia de Idioma (i18nextLng):',
        descKey: 'privacy.secCookiesItem2Desc',
        descDefault: 'Guarda el idioma seleccionado (ES, EN, PT, FR, DE, PL, BG, RO) para mostrar la interfaz en su lengua preferida.',
      },
      {
        titleKey: 'privacy.secCookiesItem3Title',
        titleDefault: 'Canal WebSocket Seguro:',
        descKey: 'privacy.secCookiesItem3Desc',
        descDefault: 'Mantiene la conexión en tiempo real para la recepción de notificaciones operativas inmediatas.',
      },
    ],
    legalNoteKey: 'privacy.secCookiesLegalNote',
    legalNoteDefault: '* Conforme al Art. 22.2 de la LSSI-CE y la Directiva ePrivacy europea, estas tecnologías técnicas esenciales no requieren consentimiento previo al ser indispensables para la prestación del servicio solicitado.',
  },
  {
    id: 'sec2',
    icon: Camera,
    titleKey: 'privacy.sec2Title',
    titleDefault: '4. Uso de Cámara, Códigos QR y Mecanismo TOTP',
    textKey: 'privacy.sec2Text',
    textDefault: 'La interacción en el aula y los fichajes incorporan tecnología QR dinámica con las siguientes garantías:',
    items: [
      {
        titleKey: 'privacy.sec2Item1Title',
        titleDefault: 'Acceso a la Cámara:',
        descKey: 'privacy.sec2Item1Desc',
        descDefault: 'El permiso de cámara solicitado en navegadores móviles/escritorio se utiliza únicamente para el escaneo en tiempo real de códigos QR en el cliente. En ningún momento se graban, transmiten ni almacenan imágenes o vídeos de su dispositivo.',
      },
      {
        titleKey: 'privacy.sec2Item2Title',
        titleDefault: 'Códigos QR Rotativos (TOTP):',
        descKey: 'privacy.sec2Item2Desc',
        descDefault: 'Los códigos QR se actualizan dinámicamente cada 20 segundos mediante algoritmos TOTP basados en el tiempo, impidiendo la falsificación, capturas de pantalla o fichajes remotos no autorizados.',
      },
      {
        titleKey: 'privacy.sec2Item3Title',
        titleDefault: 'Alternativa Manual:',
        descKey: 'privacy.sec2Item3Desc',
        descDefault: 'En caso de indisponibilidad técnica de la cámara, el sistema ofrece un método seguro de entrada manual con código numérico de un solo uso.',
      },
    ],
  },
  {
    id: 'sec3',
    icon: Lock,
    titleKey: 'privacy.sec3Title',
    titleDefault: '5. Medidas de Seguridad y Criptografía',
    textKey: 'privacy.sec3Text',
    textDefault: 'Se implementan estándares avanzados de ciberseguridad industrial para salvaguardar sus datos:',
    items: [
      {
        titleKey: 'privacy.sec3Item1Title',
        titleDefault: 'Cifrado de Credenciales y 2FA:',
        descKey: 'privacy.sec3Item1Desc',
        descDefault: 'Las contraseñas se almacenan mediante hash unidireccional BCrypt con sal única. Las claves de autenticación en dos factores (TOTP) se encriptan en base de datos mediante AES-256-GCM.',
      },
      {
        titleKey: 'privacy.sec3ItemPasskeyTitle',
        titleDefault: 'Llaves de Acceso Passkeys (FIDO2 / WebAuthn):',
        descKey: 'privacy.sec3ItemPasskeyDesc',
        descDefault: 'Autenticación asimétrica resistente al phishing basada en criptografía de curva elíptica (secp256r1/ED25519) sin contraseñas.',
      },
      {
        titleKey: 'privacy.sec3Item2Title',
        titleDefault: 'Protección contra Fuerza Bruta y Bots:',
        descKey: 'privacy.sec3Item2Desc',
        descDefault: 'Bloqueo temporal automático de cuentas ante reiterados accesos fallidos y verificación con Cloudflare Turnstile.',
      },
      {
        titleKey: 'privacy.sec3Item3Title',
        titleDefault: 'Gestión de Sesiones, Revocación y Timeout:',
        descKey: 'privacy.sec3Item3Desc',
        descDefault: 'Tokens JWT firmados con revocación inmediata (Blacklist) en logout y cierre de sesión automático por inactividad (15 min) para proteger terminales desatendidos.',
      },
      {
        titleKey: 'privacy.sec3Item4Title',
        titleDefault: 'Comunicaciones Seguras:',
        descKey: 'privacy.sec3Item4Desc',
        descDefault: 'Todo el tráfico cliente-servidor se canaliza bajo protocolos cifrados TLS 1.3 / HTTPS y WebSockets seguros (WSS).',
      },
    ],
  },
  {
    id: 'sec4',
    icon: CloudUpload,
    titleKey: 'privacy.sec4Title',
    titleDefault: '6. Trazabilidad Forense, Auditoría y Almacenamiento en la Nube',
    textKey: 'privacy.sec4Text',
    textDefault: 'Para garantizar la transparencia organizativa, integridad y disponibilidad:',
    items: [
      {
        titleKey: 'privacy.sec4Item1Title',
        titleDefault: 'Auditoría Inmutable con Hash-Chain (SHA-256):',
        descKey: 'privacy.sec4Item1Desc',
        descDefault: 'Los eventos del sistema se encadenan criptográficamente con SHA-256 enlazando cada registro con el anterior, garantizando la detección inmediata de cualquier manipulación o alteración de datos.',
      },
      {
        titleKey: 'privacy.sec4Item2Title',
        titleDefault: 'Copias de Seguridad e Integración OneDrive:',
        descKey: 'privacy.sec4Item2Desc',
        descDefault: 'Los respaldos y la documentación complementaria se sincronizan en repositorios de Microsoft OneDrive mediante la API oficial Microsoft Graph (OAuth 2.0).',
      },
    ],
  },
  {
    id: 'sec5',
    icon: UserX,
    titleKey: 'privacy.sec5Title',
    titleDefault: '7. Sus Derechos de Privacidad (RGPD / GDPR)',
    textKey: 'privacy.sec5Text',
    textDefault: 'Usted dispone de pleno control sobre sus datos conforme al Reglamento General de Protección de Datos de la Unión Europea:',
    items: [
      {
        titleKey: 'privacy.sec5Item1Title',
        titleDefault: 'Derecho de Acceso y Portabilidad:',
        descKey: 'privacy.sec5Item1Desc',
        descDefault: 'Puede solicitar y descargar en cualquier momento desde su panel de perfil un informe consolidado con toda su información y registros.',
      },
      {
        titleKey: 'privacy.sec5Item2Title',
        titleDefault: 'Derecho de Rectificación:',
        descKey: 'privacy.sec5Item2Desc',
        descDefault: 'Tiene derecho a actualizar sus credenciales, claves 2FA y datos personales.',
      },
      {
        titleKey: 'privacy.sec5Item3Title',
        titleDefault: 'Derecho al Olvido / Supresión:',
        descKey: 'privacy.sec5Item3Desc',
        descDefault: 'Puede solicitar la eliminación permanente de su cuenta. Dicha acción revocará inmediatamente sus credenciales y desasociará sus datos según la normativa laboral aplicable.',
      },
      {
        titleKey: 'privacy.sec5Item4Title',
        titleDefault: 'Derecho de Oposición y Limitación:',
        descKey: 'privacy.sec5Item4Desc',
        descDefault: 'Puede consultar a la administración de la empresa o delegado de protección de datos el alcance de los tratamientos efectuados.',
      },
    ],
  },
  {
    id: 'sec6',
    icon: Scale,
    titleKey: 'privacy.sec6Title',
    titleDefault: '8. Base Jurídica del Tratamiento',
    textKey: 'privacy.sec6Text',
    textDefault: 'El tratamiento de los datos se fundamenta en el cumplimiento de las obligaciones legales en materia de registro de jornada y prevención de riesgos laborales (Art. 6.1.c RGPD), en la ejecución de la relación laboral y planes de formación corporativa (Art. 6.1.b RGPD), y en el interés legítimo de la organización para salvaguardar la seguridad de sus sistemas e instalaciones (Art. 6.1.f RGPD).',
    items: [],
  },
];

function PrivacySection({ section, t }) {
  const Icon = section.icon;
  const hasItems = section.items.length > 0;

  return (
    <div>
      <h2 className="text-base sm:text-lg font-bold text-slate-800 dark:text-slate-100 flex items-center gap-2.5 mb-3 pb-2 border-b border-slate-200/60 dark:border-slate-800">
        <span className="flex items-center justify-center w-8 h-8 rounded-xl bg-[#b3c34c]/15 text-[#73841e] dark:text-[#d4e84a] flex-shrink-0">
          <Icon size={15} aria-hidden="true" />
        </span>
        <span>{t(section.titleKey, section.titleDefault)}</span>
      </h2>
      <p className={`text-slate-600 dark:text-slate-300 ${hasItems ? 'mb-3' : 'mb-0'}`}>
        {t(section.textKey, section.textDefault)}
      </p>
      {hasItems && (
        <ul className="list-disc pl-5 space-y-2 text-slate-600 dark:text-slate-300">
          {section.items.map((item) => (
            <li key={item.titleKey}>
              <strong className="text-slate-800 dark:text-slate-200">{t(item.titleKey, item.titleDefault)}</strong>{' '}
              {t(item.descKey, item.descDefault)}
            </li>
          ))}
        </ul>
      )}
      {section.legalNoteKey && (
        <p className="text-xs text-slate-500 dark:text-slate-400 mt-2 italic">
          {t(section.legalNoteKey, section.legalNoteDefault)}
        </p>
      )}
    </div>
  );
}

export default function PrivacyPolicy() {
  const navigate = useNavigate();
  const { t } = useTranslation();

  useEffect(() => {
    window.scrollTo(0, 0);
  }, []);

  return (
    <div className="da-container">
      <div className="da-card">
        {/* BOTÓN VOLVER */}
        <div className="flex items-center justify-between mb-4">
          <button
            type="button"
            onClick={() => navigate(-1)}
            className="inline-flex items-center gap-2 px-4 py-2.5 rounded-2xl bg-white/50 dark:bg-slate-800/50 border border-white/70 dark:border-white/10 text-slate-700 dark:text-slate-200 hover:text-slate-950 dark:hover:text-white hover:bg-white/80 dark:hover:bg-slate-700/80 text-xs sm:text-sm font-semibold transition duration-200 shadow-xs cursor-pointer"
          >
            <ArrowLeft size="1em" aria-hidden="true" />
            <span>{t('common.back', 'Volver')}</span>
          </button>
        </div>

        {/* CABECERA CENTRADA */}
        <div className="text-center mb-8 pb-6 border-b border-white/40 dark:border-white/10">
          <div className="mx-auto mb-3 flex items-center justify-center w-16 h-16 rounded-2xl bg-[#b3c34c]/20 border border-[#b3c34c]/40 text-[#73841e] dark:text-[#d4e84a] shadow-xs">
            <ShieldCheck size={30} aria-hidden="true" />
          </div>
          <h1 className="text-2xl sm:text-3xl font-extrabold text-slate-800 dark:text-slate-100 mb-2">
            {t('privacy.title', 'Política de Privacidad y Protección de Datos')}
          </h1>
          <p className="text-xs sm:text-sm font-medium text-slate-500 dark:text-slate-400 mb-0">
            {t('privacy.lastUpdated', 'Última actualización: Agosto de 2026')} • Distribution Academy
          </p>
        </div>

        <div className="text-left space-y-8 text-slate-700 dark:text-slate-300 text-sm leading-relaxed">
          {PRIVACY_SECTIONS.map((section) => (
            <PrivacySection key={section.id} section={section} t={t} />
          ))}

          <div className="mt-8 p-4 rounded-2xl text-center bg-white/40 dark:bg-slate-800/40 border border-white/60 dark:border-white/10">
            <p className="text-xs text-slate-500 dark:text-slate-400 mb-0">
              {t('privacy.footerNotice', 'Al utilizar Distribution Academy Smart Check-in System, usted reconoce haber leído y comprendido esta Política de Privacidad, consintiendo el tratamiento conforme a las finalidades indicadas.')}
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}
