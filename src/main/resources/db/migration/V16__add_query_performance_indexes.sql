-- ====================================================================
-- SMART CHECK-IN SYSTEM - MIGRATION V16: QUERY & HOT-PATH INDEXES
-- ====================================================================

-- 1. Formations: composite index for active formations of the day (status, is_closed, formation_date)
CREATE INDEX IF NOT EXISTS idx_formations_status_closed_date ON formations(status, is_closed, formation_date);

-- 2. Formation Attendances: index on check_in_date for countByCheckInDateBetween / IsNotNull
CREATE INDEX IF NOT EXISTS idx_formation_attendances_checkin_date ON formation_attendances(check_in_date);

-- 3. Checkins: composite index for pending auto-checkout rectifications per user
CREATE INDEX IF NOT EXISTS idx_checkins_user_autocheckout ON checkins(user_id, is_auto_checkout, is_rectified, check_in_date DESC);

-- 4. Checkins: composite index for offline audit feed sorted by offline_timestamp
CREATE INDEX IF NOT EXISTS idx_checkins_offline_ts ON checkins(is_offline, offline_timestamp DESC);

-- 5. Formation Documents: foreign key index for @ElementCollection document_urls lookup
CREATE INDEX IF NOT EXISTS idx_formation_documents_formation_id ON formation_documents(formation_id);
