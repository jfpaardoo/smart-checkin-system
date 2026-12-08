import { useState, useEffect, useRef, useCallback } from "react";
import L from "leaflet";
import {
  createCustomIcon,
  parseCoord,
  reverseGeocodeCoords,
  searchGeocodingLocations,
} from "./locationPickerUtils";

export function useLocationMap({ latitude, longitude, radiusMeters, address, onLocationChange, t }) {
  const mapContainerRef = useRef(null);
  const mapInstanceRef = useRef(null);
  const markerRef = useRef(null);
  const circleRef = useRef(null);
  const searchContainerRef = useRef(null);
  const debounceTimerRef = useRef(null);

  const [searchQuery, setSearchQuery] = useState(address || "");
  const [searchResults, setSearchResults] = useState([]);
  const [isDropdownOpen, setIsDropdownOpen] = useState(false);
  const [searching, setSearching] = useState(false);
  const [locating, setLocating] = useState(false);
  const [reverseGeocoding, setReverseGeocoding] = useState(false);

  const defaultLat = 40.4168;
  const defaultLng = -3.7038;
  const currentLat = parseCoord(latitude);
  const currentLng = parseCoord(longitude);
  const hasCoordinates = currentLat !== null && currentLng !== null;

  useEffect(() => {
    const handleClickOutside = (event) => {
      if (searchContainerRef.current && !searchContainerRef.current.contains(event.target)) {
        setIsDropdownOpen(false);
      }
    };
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  const updateLocation = useCallback(
    async (lat, lng, newAddress = null) => {
      let resolvedAddress = newAddress;
      if (resolvedAddress === null) {
        setReverseGeocoding(true);
        try {
          const addr = await reverseGeocodeCoords(lat, lng);
          if (addr) {
            resolvedAddress = addr;
            setSearchQuery(addr);
          }
        } finally {
          setReverseGeocoding(false);
        }
      }

      onLocationChange({
        latitude: Number.parseFloat(lat.toFixed(6)),
        longitude: Number.parseFloat(lng.toFixed(6)),
        address: resolvedAddress !== null ? resolvedAddress : address,
      });
    },
    [address, onLocationChange]
  );

  const syncMarkerAndCircle = useCallback((lat, lng, radius) => {
    const map = mapInstanceRef.current;
    if (!map) return;

    const latLng = [lat, lng];
    const circleRadius = radius ? Number.parseInt(radius, 10) : 100;

    if (!markerRef.current) {
      markerRef.current = L.marker(latLng, {
        icon: createCustomIcon(),
        draggable: true,
      }).addTo(map);
    } else {
      markerRef.current.setLatLng(latLng);
    }

    if (!circleRef.current) {
      circleRef.current = L.circle(latLng, {
        radius: circleRadius,
        color: "#2563eb",
        fillColor: "#3b82f6",
        fillOpacity: 0.25,
        weight: 2.5,
        dashArray: "6, 6",
      }).addTo(map);
    } else {
      circleRef.current.setLatLng(latLng);
      circleRef.current.setRadius(circleRadius);
    }
  }, []);

  const fetchGeocodingResults = useCallback(async (queryText) => {
    if (!queryText || queryText.trim().length < 2) {
      setSearchResults([]);
      setIsDropdownOpen(false);
      return;
    }

    setSearching(true);
    try {
      const results = await searchGeocodingLocations(queryText.trim());
      setSearchResults(results);
      setIsDropdownOpen(results.length > 0);
    } catch (err) {
      console.error("Geocoding search error:", err);
      setSearchResults([]);
      setIsDropdownOpen(false);
    } finally {
      setSearching(false);
    }
  }, []);

  const handleInputChange = (e) => {
    const value = e.target.value;
    setSearchQuery(value);
    if (debounceTimerRef.current) clearTimeout(debounceTimerRef.current);
    if (!value || value.trim().length < 2) {
      setSearchResults([]);
      setIsDropdownOpen(false);
      return;
    }
    debounceTimerRef.current = setTimeout(() => {
      void fetchGeocodingResults(value);
    }, 350);
  };

  const handleSearchSubmit = (e) => {
    e?.preventDefault();
    if (debounceTimerRef.current) clearTimeout(debounceTimerRef.current);
    void fetchGeocodingResults(searchQuery);
  };

  const handleSelectResult = (result) => {
    const lat = result.lat;
    const lng = result.lon;
    const displayName = result.displayName;

    setSearchQuery(displayName);
    setIsDropdownOpen(false);
    setSearchResults([]);

    if (mapInstanceRef.current) {
      mapInstanceRef.current.flyTo([lat, lng], 17, { animate: true, duration: 1.0 });
      syncMarkerAndCircle(lat, lng, radiusMeters);
    }

    void updateLocation(lat, lng, displayName);
  };

  useEffect(() => {
    if (!mapContainerRef.current) return undefined;

    if (!mapInstanceRef.current) {
      const initialLat = hasCoordinates ? currentLat : defaultLat;
      const initialLng = hasCoordinates ? currentLng : defaultLng;
      const initialZoom = hasCoordinates ? 16 : 6;

      const map = L.map(mapContainerRef.current, {
        center: [initialLat, initialLng],
        zoom: initialZoom,
        zoomControl: true,
      });

      L.tileLayer("https://{s}.tile.openstreetmap.org/{z}/{x}/{y}.png", {
        attribution: '&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a> contributors',
        maxZoom: 19,
      }).addTo(map);

      mapInstanceRef.current = map;

      const handleMapClick = (e) => {
        const { lat, lng } = e.latlng;
        setIsDropdownOpen(false);
        syncMarkerAndCircle(lat, lng, radiusMeters);
        void updateLocation(lat, lng);
      };

      map.on("click", handleMapClick);
      if (hasCoordinates) syncMarkerAndCircle(initialLat, initialLng, radiusMeters);

      return () => {
        if (markerRef.current) {
          markerRef.current.off("dragend");
          markerRef.current = null;
        }
        map.off("click", handleMapClick);
        map.remove();
        mapInstanceRef.current = null;
      };
    }

    return undefined;
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (hasCoordinates) {
      syncMarkerAndCircle(currentLat, currentLng, radiusMeters);
    } else {
      if (markerRef.current && mapInstanceRef.current) {
        mapInstanceRef.current.removeLayer(markerRef.current);
        markerRef.current = null;
      }
      if (circleRef.current && mapInstanceRef.current) {
        mapInstanceRef.current.removeLayer(circleRef.current);
        circleRef.current = null;
      }
    }

    const marker = markerRef.current;
    if (!marker) return undefined;

    const handleDragEnd = (e) => {
      const position = e.target.getLatLng();
      syncMarkerAndCircle(position.lat, position.lng, radiusMeters);
      void updateLocation(position.lat, position.lng);
    };
    marker.on("dragend", handleDragEnd);

    return () => {
      marker.off("dragend", handleDragEnd);
    };
  }, [currentLat, currentLng, hasCoordinates, radiusMeters, syncMarkerAndCircle, updateLocation]);

  const handleDetectGPS = () => {
    if (!navigator.geolocation) {
      alert(t ? t("companies.gpsNotSupported", "Geolocalización no soportada en este navegador.") : "GPS no soportado");
      return;
    }

    setLocating(true);
    navigator.geolocation.getCurrentPosition(
      (pos) => {
        setLocating(false);
        const lat = pos.coords.latitude;
        const lng = pos.coords.longitude;
        if (mapInstanceRef.current) {
          mapInstanceRef.current.flyTo([lat, lng], 17, { animate: true, duration: 1.0 });
          syncMarkerAndCircle(lat, lng, radiusMeters);
        }
        void updateLocation(lat, lng);
      },
      (err) => {
        setLocating(false);
        console.error("GPS error:", err);
        alert(t ? t("companies.gpsError", "No se pudo obtener la posición GPS actual.") : "Error al obtener GPS");
      },
      { enableHighAccuracy: true, timeout: 10000 }
    );
  };

  return {
    mapContainerRef,
    searchContainerRef,
    searchQuery,
    setSearchQuery,
    searchResults,
    setSearchResults,
    isDropdownOpen,
    setIsDropdownOpen,
    searching,
    locating,
    reverseGeocoding,
    currentLat,
    currentLng,
    hasCoordinates,
    handleInputChange,
    handleSearchSubmit,
    handleSelectResult,
    handleDetectGPS,
  };
}
