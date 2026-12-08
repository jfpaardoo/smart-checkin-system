import React from "react";
import "leaflet/dist/leaflet.css";
import { LocationSearchInput, LocationMapCanvas } from "./LocationMapSubcomponents";
import { useLocationMap } from "./useLocationMap";

export default function LocationMapPicker({
  latitude,
  longitude,
  radiusMeters = 100,
  address,
  onLocationChange,
  t,
}) {
  const mapState = useLocationMap({
    latitude,
    longitude,
    radiusMeters,
    address,
    onLocationChange,
    t,
  });

  return (
    <div className="flex flex-col gap-3 relative">
      <style>{`
        .leaflet-custom-marker-pin,
        .leaflet-marker-icon.leaflet-div-icon {
          background: transparent !important;
          border: none !important;
          box-shadow: none !important;
        }
      `}</style>

      <LocationSearchInput
        searchContainerRef={mapState.searchContainerRef}
        searching={mapState.searching}
        searchQuery={mapState.searchQuery}
        handleInputChange={mapState.handleInputChange}
        handleSearchSubmit={mapState.handleSearchSubmit}
        searchResults={mapState.searchResults}
        isDropdownOpen={mapState.isDropdownOpen}
        setIsDropdownOpen={mapState.setIsDropdownOpen}
        setSearchQuery={mapState.setSearchQuery}
        setSearchResults={mapState.setSearchResults}
        handleSelectResult={mapState.handleSelectResult}
        locating={mapState.locating}
        handleDetectGPS={mapState.handleDetectGPS}
        t={t}
      />

      <LocationMapCanvas
        mapContainerRef={mapState.mapContainerRef}
        hasCoordinates={mapState.hasCoordinates}
        radiusMeters={radiusMeters}
        reverseGeocoding={mapState.reverseGeocoding}
        currentLat={mapState.currentLat}
        currentLng={mapState.currentLng}
      />
    </div>
  );
}
