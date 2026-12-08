import React from "react";
import { CheckCircle2, Crosshair, Layers, Loader2, Search, X, Compass } from 'lucide-react';
import { getPlaceIcon } from "./locationPickerUtils";

export function LocationSearchInput({
  searchContainerRef,
  searching,
  searchQuery,
  handleInputChange,
  handleSearchSubmit,
  searchResults,
  isDropdownOpen,
  setIsDropdownOpen,
  setSearchQuery,
  setSearchResults,
  handleSelectResult,
  locating,
  handleDetectGPS,
  t
}) {
  return (
    <div ref={searchContainerRef} className="relative z-30">
      <div className="flex flex-col sm:flex-row items-stretch gap-2">
        <div className="relative flex-1">
          <div className="relative flex items-center">
            <div className="absolute left-4 top-1/2 -translate-y-1/2 pointer-events-none z-10 text-slate-400">
              {searching ? (
                <Loader2 size="1em" className="animate-spin text-sm text-[#73841e] dark:text-[#d4e84a]" aria-hidden="true" />
              ) : (
                <Search size="1em" className="text-sm text-slate-400 dark:text-slate-500" aria-hidden="true" />
              )}
            </div>

            <input
              type="text"
              value={searchQuery}
              onChange={handleInputChange}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.nativeEvent.isComposing) {
                  e.preventDefault();
                  handleSearchSubmit(e);
                }
              }}
              onFocus={() => {
                if (searchResults.length > 0) setIsDropdownOpen(true);
              }}
              placeholder={
                t
                  ? t("companies.searchAddressPlaceholder", "Buscar dirección, polígono, sede o ciudad...")
                  : "Buscar dirección o sede..."
              }
              style={{
                paddingLeft: "42px",
                paddingRight: searchQuery ? "42px" : "16px",
              }}
              className="da-glass-search-input text-xs sm:text-sm w-full"
              autoComplete="off"
            />

            {searchQuery && (
              <button
                type="button"
                onClick={() => {
                  setSearchQuery("");
                  setSearchResults([]);
                  setIsDropdownOpen(false);
                }}
                className="absolute right-3.5 top-1/2 -translate-y-1/2 p-1 rounded-md text-slate-400 hover:text-slate-600 dark:hover:text-slate-200 transition cursor-pointer z-10"
                title="Limpiar búsqueda"
                aria-label="Limpiar búsqueda"
              >
                <X size={13} aria-hidden="true" />
              </button>
            )}
          </div>

          {isDropdownOpen && searchResults.length > 0 && (
            <div className="absolute top-full left-0 right-0 mt-2 bg-white/95 dark:bg-slate-900/95 backdrop-blur-2xl border border-slate-200 dark:border-slate-700/80 rounded-2xl shadow-2xl overflow-hidden divide-y divide-slate-100 dark:divide-slate-800/60 max-h-72 overflow-y-auto z-[99999] da-fade-in">
              <div className="px-3.5 py-2 bg-slate-50/80 dark:bg-slate-800/80 text-[11px] font-bold uppercase tracking-wider text-slate-500 dark:text-slate-400 flex items-center gap-1.5 border-b border-slate-200/50 dark:border-slate-700/50">
                <Compass size="1em" className="text-[#8a9e29] dark:text-[#d4e84a]" aria-hidden="true" />
                <span>Sugerencias de Ubicación ({searchResults.length})</span>
              </div>

              {searchResults.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => handleSelectResult(item)}
                  className="w-full text-left px-3.5 py-3 hover:bg-[#b3c34c]/15 dark:hover:bg-[#b3c34c]/20 transition flex items-start gap-3 cursor-pointer group"
                >
                  <div className="p-2 rounded-xl bg-rose-500/10 text-rose-600 dark:text-rose-400 group-hover:bg-rose-500 group-hover:text-white transition-colors flex-shrink-0 mt-0.5 shadow-xs">
                    {getPlaceIcon(item.type)}
                  </div>

                  <div className="min-w-0 flex-1">
                    <div className="text-xs font-bold text-slate-800 dark:text-slate-100 group-hover:text-[#73841e] dark:group-hover:text-[#d4e84a] transition-colors truncate">
                      {item.primaryName}
                    </div>
                    {item.secondaryAddress && (
                      <div className="text-[11px] text-slate-500 dark:text-slate-400 line-clamp-1 leading-snug mt-0.5">
                        {item.secondaryAddress}
                      </div>
                    )}
                  </div>
                </button>
              ))}
            </div>
          )}
        </div>

        <button
          type="button"
          onClick={handleDetectGPS}
          disabled={locating}
          className="px-4 py-2.5 rounded-2xl bg-white/80 dark:bg-slate-800/80 border border-white/60 dark:border-white/10 hover:border-[#b3c34c] text-slate-700 dark:text-slate-200 hover:text-[#73841e] dark:hover:text-[#d4e84a] text-xs font-bold inline-flex items-center justify-center gap-2 shadow-xs transition cursor-pointer disabled:opacity-50 min-h-[42px]"
          title="Detectar GPS actual"
        >
          {locating ? <Loader2 size="1em" className="animate-spin text-[#73841e]" aria-hidden="true" /> : <Crosshair size="1em" className="text-emerald-500" aria-hidden="true" />}
          <span className="whitespace-nowrap">{t ? t("companies.myGpsLocation", "Mi GPS") : "Mi GPS"}</span>
        </button>
      </div>
    </div>
  );
}

export function LocationMapCanvas({ mapContainerRef, hasCoordinates, radiusMeters, reverseGeocoding, currentLat, currentLng }) {
  return (
    <>
      <div className="relative rounded-3xl overflow-hidden border border-white/60 dark:border-white/10 shadow-md">
        <div ref={mapContainerRef} style={{ height: "320px", width: "100%", zIndex: 1 }} className="rounded-3xl" />

        <div className="absolute top-3 right-3 z-[400] px-3 py-1.5 rounded-xl bg-white/90 dark:bg-slate-900/90 backdrop-blur-md border border-white/50 dark:border-white/10 shadow-xs text-[11px] font-semibold text-slate-700 dark:text-slate-300 flex items-center gap-1.5 pointer-events-none">
          <Layers size="1em" className="text-blue-500" aria-hidden="true" />
          <span>{hasCoordinates ? `${radiusMeters || 100}m geocerca activa` : "Haz clic en el mapa para situar la sede"}</span>
        </div>

        {reverseGeocoding && (
          <div className="absolute bottom-3 left-3 z-[400] px-3 py-1.5 rounded-xl bg-white/90 dark:bg-slate-900/90 backdrop-blur-md border border-white/50 dark:border-white/10 shadow-xs text-[11px] font-semibold text-slate-600 dark:text-slate-300 flex items-center gap-2">
            <Loader2 size="1em" className="animate-spin text-[#73841e]" aria-hidden="true" />
            <span>Resolviendo dirección física...</span>
          </div>
        )}
      </div>

      {hasCoordinates && (
        <div className="flex flex-wrap items-center justify-between gap-2 p-3 rounded-2xl bg-emerald-500/10 border border-emerald-500/20 text-emerald-800 dark:text-emerald-300 text-xs">
          <div className="flex items-center gap-2">
            <CheckCircle2 size="1em" className="text-emerald-600 dark:text-emerald-400 flex-shrink-0" aria-hidden="true" />
            <span>
              <strong>Ubicación fijada:</strong> Lat {currentLat.toFixed(6)}, Lng {currentLng.toFixed(6)} (Radio: {radiusMeters || 100}m)
            </span>
          </div>
          <span className="text-[11px] text-slate-500 dark:text-slate-400">Puedes arrastrar la marca o hacer clic en otra zona del mapa</span>
        </div>
      )}
    </>
  );
}
