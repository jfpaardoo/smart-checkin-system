pub fn verify_password(plain: &str, hash: &str) -> bool {
    bcrypt::verify(plain, hash).unwrap_or(false)
}

pub fn hash_password(plain: &str) -> Result<String, bcrypt::BcryptError> {
    bcrypt::hash(plain, bcrypt::DEFAULT_COST)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bcrypt_round_trip() {
        let hash = hash_password("TestPass123!").unwrap();
        assert!(verify_password("TestPass123!", &hash));
        assert!(!verify_password("WrongPass", &hash));
    }

    #[test]
    fn verifies_java_seed_admin_bcrypt_hash() {
        // From V1__init_schema.sql / data-postgres.sql seed user admin1 (password: 4dm1n)
        let java_seed_hash = "$2a$10$nMmTWAhPTqXqLDJTag3prumFrAJpsYtroxf0ojesFYq0k4PmcbWUS";
        assert!(verify_password("4dm1n", java_seed_hash));
        assert!(!verify_password("wrong", java_seed_hash));
    }
}
