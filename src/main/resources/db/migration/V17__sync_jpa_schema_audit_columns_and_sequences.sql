-- V17: Synchronize JPA BaseEntity audit columns, entity_sequence, and column types with Hibernate entities

-- 1. Sequence used by BaseEntity (@SequenceGenerator initialValue = 100, default allocationSize = 50)
CREATE SEQUENCE IF NOT EXISTS entity_sequence START WITH 100 INCREMENT BY 50;

-- 2. Audit columns inherited from BaseEntity (created_at, updated_at) on all BaseEntity tables
ALTER TABLE appusers ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE appusers ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE audit_logs ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE audit_logs ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE authorities ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE authorities ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE checkins ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE checkins ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE cloud_settings ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE cloud_settings ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE companies ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE companies ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE departments ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE departments ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE formation_attendances ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE formation_attendances ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE formations ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE formations ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE password_reset_tokens ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE password_reset_tokens ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE platform_statistics ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE platform_statistics ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE push_subscriptions ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE push_subscriptions ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE user_passkeys ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE user_passkeys ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

ALTER TABLE user_sessions ADD COLUMN IF NOT EXISTS created_at TIMESTAMP;
ALTER TABLE user_sessions ADD COLUMN IF NOT EXISTS updated_at TIMESTAMP;

-- 3. Align column types with JPA entity definitions for Hibernate ddl-auto=validate
ALTER TABLE platform_statistics ALTER COLUMN active_formations TYPE BIGINT;
ALTER TABLE jwt_blacklisted_tokens ALTER COLUMN token TYPE VARCHAR(1000);
